"""Installed package UI checks. All data is synthetic and confined to the CI account."""
import hmac
import json
import os
import re
import shutil
import socket
import struct
import subprocess
import time
import urllib.request
import zlib
from pathlib import Path

display = os.environ['GDK_BACKEND']
home = Path.home()
if (os.environ.get('SV_TEST_RUNNER') != 'github-hosted' or not home.name.startswith('linux-ui.')
        or home.parent != Path(os.environ['RUNNER_TEMP']) or display not in ('x11', 'wayland')):
    raise SystemExit('Disposable CI profile required')
wayland = display == 'wayland'
fixtures = Path('crates/vault-core/tests/fixtures').resolve()
master = 'Synthetic-Linux-UI-01'
with socket.socket() as listener:
    listener.bind(('127.0.0.1', 0))
    port = listener.getsockname()[1]
server = 'http://127.0.0.1:' + str(port)


def request(route, payload=None):
    data = json.dumps(payload).encode() if payload is not None else None
    req = urllib.request.Request(server + route, data=data, headers={'Content-Type': 'application/json'})
    with urllib.request.urlopen(req, timeout=30) as response:
        return json.load(response)['value']


def wait(predicate, stage):
    deadline = time.monotonic() + 20
    while time.monotonic() < deadline:
        if predicate():
            return
        time.sleep(.15)
    raise RuntimeError('UI check timed out during ' + stage)


def ready():
    try:
        return request('/status')['ready']
    except OSError:
        return False


def js(script, *args):
    return request('/session/' + session + '/execute/sync', {'script': script, 'args': args})


def click(selector):
    wait(lambda: js('''
        const node = document.querySelector(arguments[0])
        if (!node || node.disabled) return false
        node.click()
        return true
    ''', selector), selector)


def fill(name, value):
    wait(lambda: js('''
        const node = document.querySelector('[name="' + arguments[0] + '"]')
        if (!node || node.disabled) return false
        node.value = arguments[1]
        return true
    ''', name, value), name)


def choose_file(path, selector='dialog .primary'):
    if wayland and path.parent != home:
        shutil.copyfile(path, home / path.name)
    click(selector)
    if not wayland:
        time.sleep(1.5)
        subprocess.run(['xdotool', 'key', 'ctrl+l', 'sleep', '0.3', 'key', 'ctrl+a', 'type', '--delay', '4', str(path)],
                       timeout=8, check=True)
        time.sleep(.5)
        subprocess.run(['xdotool', 'key', 'Return'], timeout=5, check=True)


def transfer_complete():
    wait(lambda: js("return !document.querySelector('dialog[open]') || !!document.querySelector('dialog [role=alert]')"),
         'GTK file selection')
    if js("return !!document.querySelector('dialog[open]')"):
        raise RuntimeError('Transfer rejected after native file selection')


def import_csv(name, review):
    click('button[aria-label="导入账号"]')
    choose_file(fixtures / 'csv' / name)
    if review:
        wait(lambda: js("return !!document.querySelector('dialog [data-review=yes]:enabled')"),
             'CSV review ' + name)
    else:
        # A standard file without conflicts must not require another click.
        transfer_complete()


def csv_batch(samples, repeat=False):
    count = 8 if repeat else 0
    for name, rows in samples.items():
        expected = []
        for i, reason in enumerate(rows, 1):
            if reason == 'new' and not repeat:
                continue
            code = {'new': 'conflict', 'batch_duplicate': 'duplicate'}.get(reason, reason)
            expected.append([i, code])
        import_csv(name, bool(expected))
        if expected:
            actual = js('''return Array.from(document.querySelectorAll('dialog [data-reason][data-row]'),
                n => [Number(n.dataset.row), n.dataset.reason])''')
            if actual != expected:
                raise RuntimeError('Unexpected CSV classifications: ' + name)
            if js("return !!document.querySelector('dialog input:checked')"):
                raise RuntimeError('Conflict defaulted to keep both')
            click('dialog [data-review=yes]')
            transfer_complete()
        added = len(rows) - len(expected)
        count += added
        if js("return document.querySelectorAll('.select-entry').length") != count:
            raise RuntimeError('Unexpected account count after ' + name)
        print('PASS native CSV', name, 'added', added, 'skipped', len(expected))


def csv_checks():
    expected = json.loads((fixtures / 'csv-expected.json').read_text())
    mapping = '05-needs-mapping.csv'
    samples = {name: expected[name] for name in sorted(expected) if name != mapping}
    confirm = 'dialog [data-review="yes"]'
    database = home / 'data/com.yui100901.secretvault/vault.sqlite3'
    wait(lambda: js("return !!document.querySelector('.shell')"), 'empty vault')
    initial = database.read_bytes()
    import_csv(mapping, True)
    if js("return Array.from(document.querySelectorAll('dialog select'), n => n.value)") != [
            'name', 'url', 'username', 'password', 'note']:
        raise RuntimeError('Incorrect column mapping')
    click(confirm)
    wait(lambda: js("return !document.querySelector('dialog select')"), 'mapped row preview')
    if initial != database.read_bytes():
        raise RuntimeError('Mapping wrote before confirmation')
    click(confirm)
    transfer_complete()
    if not js("""
        return document.querySelector('.account h1')?.textContent === '自定义格式'
            && document.querySelector('.select-entry span')?.textContent === 'demo'
            && !!document.querySelector('button[aria-label="查看敏感备注"]')
            && !document.querySelector('.account .note')
    """):
        raise RuntimeError('Incorrect mapped account or private note classification')
    click('.detail-footer .danger')
    fill('master', master)
    click('dialog .destructive')
    wait(lambda: js("return !document.querySelector('dialog[open], .select-entry')"), 'empty test vault')
    print('PASS native CSV mapping, explicit confirmation and private note')

    csv_batch(samples)
    before = database.read_bytes()
    import_csv(mapping, True)
    if js("return document.querySelectorAll('dialog select').length") != 5:
        raise RuntimeError('Unknown header did not prompt for mapping')
    click('dialog .actions button[type="button"]')
    transfer_complete()
    if before != database.read_bytes():
        raise RuntimeError('Cancelled CSV mapping changed the vault')
    print('PASS native CSV 14 rows: 8 new, 1 duplicate, 3 conflicts, 1 invalid, 1 awaiting mapping')

    # Enrich a record before replay. Default skips must preserve the entire DB,
    # including extra credentials and favorite order, not just the count.
    wait(lambda: js("return document.hasFocus()"), 'focus after CSV chooser')
    click('.list-row:first-child .select-entry')
    click('.account .tools button:last-child')
    fill('totp', 'JBSWY3DPEHPK3PXP')
    js("""document.querySelector('[name=totp]').dispatchEvent(new Event('input', {bubbles:true}))""")
    wait(lambda: js("return !!document.querySelector('.totp-editor [role=status]')"), 'TOTP review')
    fill('backupCodes', '000042')
    click('dialog .primary')
    wait(lambda: js('''return !!document.querySelector('.account .otp')
        && !!document.querySelector('button[aria-label^="查看备用码"]')'''), 'edited CSV account')
    click('.list-row:first-child .star')
    wait(lambda: js("return !!document.querySelector('.list-row:first-child .marked')"), 'favorite')
    enriched = database.read_bytes()
    csv_batch(samples, repeat=True)
    if enriched != database.read_bytes():
        raise RuntimeError('Default reimport rewrote the vault')
    print('PASS native CSV reimport preserved the enriched vault byte for byte')


def restore_checks():
    # All files and the database belong to this runner's disposable profile.
    database = home / 'data/com.yui100901.secretvault/vault.sqlite3'
    source = home / 'original.svault'
    rotated = 'Synthetic-Rotated-02'

    def unlock(password):
        wait(lambda: js("return !!document.querySelector('.welcome')"), 'locked after transition')
        fill('master', password)
        click('.welcome .primary')
        wait(lambda: js("return document.querySelectorAll('.select-entry').length === 11"), 'unlock all records')

    def verify_snapshot(path):
        if path.stat().st_mode & 0o777 != 0o600 or not path.read_bytes().startswith(b'PVLTSNP1'):
            raise RuntimeError('Expected a private vault snapshot')

    unlock(master)
    click('button[aria-label="整库备份与恢复"]')
    choose_file(source)
    transfer_complete()
    verify_snapshot(source)
    click('button[aria-label="安全与解锁"]')
    wait(lambda: js("""return document.querySelector('dialog .device-notice')?.textContent.includes('不支持快捷解锁')
        && !document.querySelector('.security-settings section button')"""), 'Linux settings without a biometric key')
    click('dialog button[aria-label="修改主密码"]')
    fill('master', master)
    fill('password', rotated)
    fill('repeat', rotated)
    click('dialog .primary')
    unlock(rotated)
    for cancel in (True, False):
        protected = home / ('before-cancel.svault' if cancel else 'before-replace.svault')
        before = database.read_bytes()
        click('button[aria-label="整库备份与恢复"]')
        click('dialog form > button[type=button]')
        fill('master', rotated)
        choose_file(protected)
        wait(lambda: js("return !!document.querySelector('dialog form > strong')"), 'verified rollback copy')
        verify_snapshot(protected)
        if cancel:
            fill('master', rotated)
            choose_file(source)
            wait(lambda: js("return !!document.querySelector('dialog [role=alert]')"), 'reject incorrect snapshot master')
            if before != database.read_bytes():
                raise RuntimeError('Failed verification changed the vault')
        fill('master', master)
        choose_file(source)
        wait(lambda: js("return !!document.querySelector('dialog .destructive:disabled')"), 'require explicit confirmation')
        if cancel:
            click('dialog .actions button[type=button]')
            transfer_complete()
            if before != database.read_bytes():
                raise RuntimeError('Cancelled restore changed the vault')
            click('button[aria-label="锁定密码本"]')
            unlock(rotated)
        else:
            click('dialog input[type=checkbox]')
            click('dialog .destructive')
            unlock(master)
    click('.list-row:nth-child(9) .select-entry')
    click('button[aria-label^="查看备用码"]')
    fill('master', master)
    click('dialog .primary')
    wait(lambda: js("return !!document.querySelector('.backup-list li:nth-child(2) .used-code')"),
         'backup status after replacement')
    click('button[aria-label="锁定密码本"]')
    wait(lambda: js("return !!document.querySelector('.welcome') && !document.querySelector('.used-code')"),
         'hide status on lock')
    print('PASS native snapshot, master rotation, wrong password, cancellation, replacement and restored backup status')


def clipboard():
    command = ['wl-paste', '--no-newline'] if wayland else ['xclip', '-selection', 'clipboard', '-o']
    return subprocess.check_output(command, timeout=5)


def copy_totp():
    click('button[aria-label="复制当前动态验证码"]')
    wait(lambda: js("return document.querySelector('[role=status]')?.textContent.includes('已复制当前')"),
         'copy TOTP')
    if not re.fullmatch(rb'[0-9]{6}', clipboard()) or js("return !!document.querySelector('dialog[open]')"):
        raise RuntimeError('Expected a direct six-digit TOTP copy')


def quick_totp_checks():
    # Reuse the QR decoder's public RFC fixture and the real GTK picker.
    path = home / 'quick.png'
    matrix = Path('src-tauri/src/qr-test.txt').read_text().splitlines()
    size = len(matrix) * 5

    def chunk(tag, data):
        return struct.pack('>I', len(data)) + tag + data + struct.pack('>I', zlib.crc32(tag + data))

    pixels = b''.join((b'\0' + b''.join((b'\0' if bit == '1' else b'\xff') * 5 for bit in row)) * 5
                      for row in matrix)
    path.write_bytes(b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', struct.pack('>IIBBBBB', size, size, 8, 0, 0, 0, 0))
                     + chunk(b'IDAT', zlib.compress(pixels)) + chunk(b'IEND', b''))

    fill('master', master)
    click('.welcome .primary')
    click('.quick-totp-button')
    choose_file(path, '.quick-totp .totp-editor .camera-trigger + button')
    wait(lambda: js("""return document.querySelector('.quick-totp [name=name]')?.value.includes('alice')
        && document.querySelector('.quick-totp [name=totp]')?.value === ''"""), 'QR name without seed')
    assert js('return document.querySelectorAll(".select-entry").length') == 11
    js("""const n = document.querySelector('.quick-totp [name=name]')
        Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(n, 'Quick OTP')
        n.dispatchEvent(new Event('input', {bubbles:true}))""")
    start = int(time.time()) - 1
    click('.quick-totp .primary')
    wait(lambda: js("""return document.querySelectorAll('.select-entry').length === 12
        && document.querySelector('.account')?.textContent.includes('Quick OTP')
        && document.querySelector('.account .otp') !== null"""), 'standalone OTP account')
    assert not js("""return !!document.querySelector('button[aria-label="查看密码"]')""")
    copy_totp()
    actual = clipboard()
    for step in range(start // 30, int(time.time()) // 30 + 1):
        digest = hmac.digest(b'12345678901234567890', step.to_bytes(8, 'big'), 'sha1')
        off = digest[-1] & 15
        value = int.from_bytes(digest[off:off+4], 'big') & 0x7fffffff
        if actual == b'%06d' % (value % 1000000):
            break
    else:
        raise RuntimeError('Unexpected copied OTP from the QR fixture')
    click('button[aria-label="锁定密码本"]')
    wait(lambda: js("return !!document.querySelector('.welcome')"), 'locked after QR')
    print('PASS installed QR picker, editable name, explicit save and direct verified TOTP copy')


def background_checks():
    # Use the installed vault and an actual second window, with the same
    # disposable fixture previously tested for default concealment.
    def settings():
        click('button[aria-label="安全与解锁"]')
        click('button[aria-label="后台保护"]')
        wait(lambda: js("return !!document.querySelector('dialog select')"), 'background settings')
        return js("""return [document.querySelector('dialog input[type=checkbox]').checked,
            document.querySelector('dialog select').value]""")

    fill('master', master)
    click('.welcome .primary')
    assert settings() == [True, '30']
    click('dialog input[type=checkbox]')
    js("""const delay = document.querySelector('dialog select')
        delay.value = '15'
        delay.dispatchEvent(new Event('change', {bubbles:true}))""")
    fill('master', master)
    click('dialog .primary')
    wait(lambda: js("return !!document.querySelector('.welcome')"), 'locked after changing settings')
    fill('master', master)
    click('.welcome .primary')
    assert settings() == [False, '15']
    click('dialog .actions button[type=button]')
    click('.list-row:nth-child(9) .select-entry')
    click('button[aria-label="查看密码"]')
    fill('master', master)
    click('dialog .primary')
    wait(lambda: js("return !!document.querySelector('.revealed')?.textContent"), 'password before leaving')
    with subprocess.Popen(['zenity', '--info', '--text=Temporary focus test']) as other:
        try:
            wait(lambda: js("return !document.hasFocus()"), 'leave while password revealed')
        finally:
            other.terminate()
    wait(lambda: js("return document.hasFocus()"), 'short return')
    click('button[aria-label="复制密码"]')
    wait(lambda: js("return document.querySelector('[role=status]')?.textContent.includes('已复制密码')"),
         'authorized password copy after short return')
    with subprocess.Popen(['zenity', '--info', '--text=Background lock test']) as other:
        try:
            wait(lambda: js("return !document.hasFocus()"), 'leave for background deadline')
            started = time.monotonic()
            wait(lambda: js("return !!document.querySelector('.welcome')"), 'custom background lock')
            assert time.monotonic() - started >= 14, 'Unexpected immediate lock'
        finally:
            other.terminate()
    print('PASS installed background settings, retained password copy and 15 second background lock')


def exercise():
    wait(lambda: js('''return document.querySelector('.welcome .device-notice')?.textContent.includes('不支持快捷解锁')
        && !document.querySelector('.setup-device input')'''), 'Linux requires master password on first launch')
    print('PASS Linux first-run password fallback without a biometric key')
    fill('master', master)
    fill('confirm', master)
    click('.welcome .primary')
    csv_checks()
    click('button[aria-label="导入账号"]')
    choose_file(fixtures / 'transfer/all.json')
    transfer_complete()
    wait(lambda: js("return document.querySelectorAll('.select-entry').length === 11"), 'JSON import')
    # The original JSON fixture follows the eight manually ordered CSV accounts.
    click('.list-row:nth-child(9) .select-entry')
    print('PASS native JSON import')
    for pos in (1, 2):
        click('button[aria-label^="打开网址 ' + str(pos) + ' "]')
        wait((home / ('opened-' + str(pos))).exists, 'default browser URL ' + str(pos))
    print('PASS both URLs through native xdg-open with isolated browser handler')
    copy_totp()
    print('PASS native clipboard and TOTP')
    click('button[aria-label="查看密码"]')
    fill('master', 'invalid-fixture')
    click('dialog .primary')
    wait(lambda: js("return !!document.querySelector('dialog [role=alert]') && !document.querySelector('.revealed')"),
         'deny wrong master')
    fill('master', master)
    click('dialog .primary')
    wait(lambda: js("return !!document.querySelector('.revealed')"), 'reauthentication')
    # A separate native window must conceal a visible value even if the user
    # does not open a new panel or change the selected record.
    with subprocess.Popen(['zenity', '--info', '--text=Temporary focus test']) as other:
        try:
            wait(lambda: js("return !document.hasFocus() && !document.querySelector('.revealed')"),
                 'hide on external focus loss')
        finally:
            other.terminate()
    wait(lambda: js("return document.hasFocus() && !document.querySelector('.revealed')"),
         'focus restored without the secret')
    print('PASS reauthentication and hide on external focus loss')
    click('button[aria-label="导出全部账号"]')
    fill('filePassword', 'Synthetic-transfer-only-02')
    fill('repeat', 'Synthetic-transfer-only-02')
    fill('master', master)
    backup = home / 'transfer.pvault'
    choose_file(backup)
    transfer_complete()
    if backup.stat().st_mode & 0o777 != 0o600 or not backup.read_bytes().startswith(b'PVLTFILE'):
        raise RuntimeError('Expected private encrypted file')
    # Re-arm Secret Vault's sensitive clipboard timer after the last chooser.
    copy_totp()
    replacement = b'non-secret-clipboard-replacement'
    writer = ['wl-copy'] if wayland else ['xclip', '-selection', 'clipboard', '-i']
    subprocess.run(writer, input=replacement, check=True, timeout=5)
    if clipboard() != replacement:
        raise RuntimeError('Unable to install an independent clipboard owner')
    click('button[aria-label="锁定密码本"]')
    wait(lambda: js("return !!document.querySelector('.welcome')"), 'lock')
    if clipboard() != replacement:
        raise RuntimeError('Overwrote another application’s clipboard')
    print('PASS native encrypted export, private file mode and preserved clipboard')
    restore_checks()
    quick_totp_checks()
    background_checks()


browser = home / 'browser'
browser.write_text("""#!/bin/sh
case "$1" in
    https://browser.example.test/preflight) touch "$HOME/ready" ;;
    https://mail.example.test/) touch "$HOME/opened-1" ;;
    https://accounts.example.test/profile) touch "$HOME/opened-2" ;;
    *) exit 1 ;;
esac
""")
browser.chmod(0o700)
environment = {**os.environ, 'TAURI_WEBVIEW_AUTOMATION': 'true', 'BROWSER': str(browser),
               'XDG_CURRENT_DESKTOP': 'X-Generic'}
# xdg-open consults x-scheme-handler before the BROWSER fallback when a
# display exists. Register our disposable handler in this profile only.
apps = Path(os.environ['XDG_DATA_HOME']) / 'applications'
apps.mkdir(mode=0o700, exist_ok=True)
desktop = 'sv-browser-test.desktop'
(apps / desktop).write_text(f'''[Desktop Entry]
Type=Application
Name=Fixture Browser
Exec={browser} %u
Terminal=false
MimeType=x-scheme-handler/http;x-scheme-handler/https;text/html;
''')
Path(os.environ['XDG_CONFIG_HOME'], 'mimeapps.list').write_text(
    '[Default Applications]\n' +
    ''.join(f'{mime}={desktop};\n' for mime in ('x-scheme-handler/https', 'x-scheme-handler/http', 'text/html')))
if shutil.which('update-desktop-database'):
    subprocess.run(['update-desktop-database', str(apps)], check=True)
handler = subprocess.check_output(['xdg-mime', 'query', 'default', 'x-scheme-handler/https'],
                                  env=environment, text=True).strip()
if handler != desktop:
    raise RuntimeError('HTTPS fixture handler not registered')
subprocess.run(['/usr/bin/xdg-open', 'https://browser.example.test/preflight'],
               env=environment, check=True, timeout=10)
wait((home / 'ready').exists, 'HTTPS handler preflight')
print('PASS isolated HTTPS handler preflight')
if wayland:
    environment['GTK3_MODULES'] = str(home / 'chooser.so')
with subprocess.Popen(['WebKitWebDriver', '--host=127.0.0.1', '--port=' + str(port)],
                      env=environment) as driver:
    try:
        wait(ready, 'WebKitWebDriver startup')
        session = request('/session', {'capabilities': {'alwaysMatch': {
            'webkitgtk:browserOptions': {'binary': '/usr/bin/secret-vault', 'args': []}
        }}})['sessionId']
        exercise()
    finally:
        driver.terminate()

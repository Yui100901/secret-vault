"""Installed package UI checks. All data is synthetic and confined to the CI account."""
import json
import os
import re
import shutil
import socket
import subprocess
import time
import urllib.request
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


def native_file(path):
    if wayland and path.suffix != '.pvault':
        shutil.copyfile(path, home / path.name)
    click('dialog .primary')
    if not wayland:
        time.sleep(1.5)
        subprocess.run(['xdotool', 'key', 'ctrl+l', 'sleep', '0.3', 'key', 'ctrl+a', 'type', '--delay', '4', str(path)],
                       timeout=8, check=True)
        time.sleep(.5)
        subprocess.run(['xdotool', 'key', 'Return'], timeout=5, check=True)
    if path.suffix == '.csv':
        click('dialog [data-review="yes"]')
    wait(lambda: js("return !document.querySelector('dialog[open]') || !!document.querySelector('dialog [role=alert]')"),
         'GTK file selection')
    if js("return !!document.querySelector('dialog[open]')"):
        raise RuntimeError('Transfer rejected after native file selection')


def clipboard():
    command = ['wl-paste', '--no-newline'] if wayland else ['xclip', '-selection', 'clipboard', '-o']
    return subprocess.check_output(command, timeout=5)


def copy_totp():
    click('button[aria-label="复制当前动态验证码"]')
    wait(lambda: js("return document.querySelector('[role=status]')?.textContent.includes('已复制当前')"),
         'copy TOTP')
    if not re.fullmatch(rb'[0-9]{6}', clipboard()) or js("return !!document.querySelector('dialog[open]')"):
        raise RuntimeError('Expected a direct six-digit TOTP copy')


def exercise():
    fill('master', master)
    fill('confirm', master)
    click('.welcome .primary')
    click('button[aria-label="导入账号"]')
    native_file(fixtures / 'transfer/all.json')
    wait(lambda: js("return document.querySelectorAll('.select-entry').length === 3"), 'JSON import')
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
    click('button[aria-label="导入账号"]')
    native_file(fixtures / 'csv/01-chromium.csv')
    wait(lambda: js("return document.querySelectorAll('.select-entry').length > 3 && !document.querySelector('.revealed')"),
         'CSV import and hide on focus loss')
    print('PASS reauthentication, focus loss and native CSV import')
    click('button[aria-label="导出全部账号"]')
    fill('filePassword', 'Synthetic-transfer-only-02')
    fill('repeat', 'Synthetic-transfer-only-02')
    fill('master', master)
    backup = home / 'transfer.pvault'
    native_file(backup)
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

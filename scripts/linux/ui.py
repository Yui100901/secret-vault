"""Installed package UI checks. All data is synthetic and confined to the CI account."""
import json
import os
import re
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


def wayland_file(path):
    # Drive the installed GTK chooser over the accessibility bus. Never traverse
    # the WebView or record field values. The only other window is closed here.
    import gi
    gi.require_version('Atspi', '2.0')
    from gi.repository import Atspi as a
    role, state = a.Role, a.StateType

    def children(node):
        for i in range(node.get_child_count()):
            child = node.get_child_at_index(i)
            if child:
                yield child

    def controls(node):
        yield node
        if node.get_role() not in (role.TREE_TABLE, role.TABLE, role.DOCUMENT_WEB, role.LIST):
            for child in children(node):
                yield from controls(child)

    def chooser():
        for app in children(a.get_desktop(0)):
            for window in children(app):
                if window.get_role() in (role.DIALOG, role.FILE_CHOOSER) and \
                        window.get_state_set().contains(state.SHOWING):
                    return window

    wait(chooser, 'GTK chooser accessibility')
    dialog = chooser()

    def entry():
        return next((n for n in controls(dialog) if n.get_role() in (role.TEXT, role.ENTRY)
                     and n.get_state_set().contains(state.SHOWING)
                     and n.get_state_set().contains(state.EDITABLE)), None)

    if entry() is None:
        subprocess.run(['wtype', '-M', 'ctrl', '-k', 'l', '-m', 'ctrl'], timeout=5, check=True)
    wait(entry, 'GTK filename field')
    field = entry()
    field.grab_focus()
    field.set_text_contents(str(path))
    if field.get_text(0, -1) != str(path):
        raise RuntimeError('GTK did not accept the synthetic fixture path')
    print('PASS native chooser accepted filename')
    time.sleep(.8)
    action = 'Save' if path.suffix == '.pvault' else 'Open'
    button = next((n for n in controls(dialog) if n.get_role() == role.PUSH_BUTTON
                   and n.get_name().replace('_', '') == action and n.get_state_set().contains(state.SHOWING)), None)
    if not button or not button.do_action(0):
        subprocess.run(['wtype', '-k', 'Return'], timeout=5, check=True)
    wait(lambda: chooser() is None, 'GTK chooser dismissal')


def native_file(path):
    click('dialog .primary')
    time.sleep(1.5)
    if wayland:
        wayland_file(path)
    else:
        subprocess.run(['xdotool', 'key', 'ctrl+l', 'sleep', '0.3', 'key', 'ctrl+a', 'type', '--delay', '4', str(path)],
                       timeout=8, check=True)
        time.sleep(.5)
        subprocess.run(['xdotool', 'key', 'Return'], timeout=5, check=True)
    wait(lambda: js("return !document.querySelector('dialog[open] .primary:disabled')"), 'GTK file selection')
    if js("return !!document.querySelector('dialog[open]')"):
        rejected = js("return !!document.querySelector('dialog [role=alert]')")
        raise RuntimeError('Transfer rejected' if rejected else 'Native chooser cancelled')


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


with subprocess.Popen(['WebKitWebDriver', '--host=127.0.0.1', '--port=' + str(port)],
                      env={**os.environ, 'TAURI_WEBVIEW_AUTOMATION': 'true'}) as driver:
    try:
        wait(ready, 'WebKitWebDriver startup')
        session = request('/session', {'capabilities': {'alwaysMatch': {
            'webkitgtk:browserOptions': {'binary': '/usr/bin/secret-vault', 'args': []}
        }}})['sessionId']
        exercise()
    finally:
        driver.terminate()

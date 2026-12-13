"""Exercise a disposable emulator through Android accessibility. Never log UI contents."""
import os
import re
import subprocess
import time
import xml.etree.ElementTree as ET

APP = 'com.yui100901.secretvault'
MASTER = 'AndroidTestOnly123'
FILE_PASSWORD = 'Synthetic-transfer-only-02'  # public fixture in tests/platform.rs
assert os.environ.get('ANDROID_SERIAL') == 'emulator-5554'
assert os.environ.get('SV_TEST_RUNNER') == 'github-hosted'


def shell(*args):
    return subprocess.run(['adb', 'shell', *args], check=True, capture_output=True,
                          encoding='utf-8', timeout=25).stdout


def launch():
    shell('am', 'start', '-W', '-n', APP + '/.MainActivity')


def snapshot(documents=False):
    # The Android emulator has no personal data. Only use the app or system picker nodes.
    path = '/data/local/tmp/sv-ui.xml'
    try:
        shell('uiautomator', 'dump', path)
        tree = ET.fromstring(shell('cat', path))
        return [n.attrib for n in tree.iter('node') if
                (n.get('package', '').endswith('.documentsui') if documents else n.get('package') == APP)]
    except (subprocess.CalledProcessError, ET.ParseError):
        return []
    finally:
        shell('rm', '-f', path)


def label(node):
    return (node.get('text') or node.get('content-desc') or '').strip()


def available(nodes, title):
    return next((n for n in nodes if title in (n.get('text'), n.get('content-desc'))), None)


def wait_ui(title):
    for _ in range(12):
        time.sleep(0.4)
        nodes = snapshot()
        if available(nodes, title):
            return nodes
    raise RuntimeError('Missing installed UI step: ' + title)


def tap(node):
    x1, y1, x2, y2 = map(int, re.findall(r'\d+', node['bounds']))
    shell('input', 'tap', str((x1+x2)//2), str((y1+y2)//2))


def press(title):
    tap(available(wait_ui(title), title))


def fill_and_submit(title, *values):
    nodes = wait_ui(title)
    fields = [n for n in nodes if n['class'] == 'android.widget.EditText'
              and n.get('password') == 'true']
    if len(fields) != len(values):
        # Some WebView versions do not expose the password property for HTML inputs.
        fields = [n for n in nodes if n['class'] == 'android.widget.EditText' and
                  '搜索' not in label(n)]
    assert len(fields) == len(values), 'Unexpected field count on ' + title
    for field, value in zip(fields, values):
        tap(field)
        shell('input', 'text', value)
    tap(available(nodes, title))


def enter_vault(first):
    wait_ui('创建个人密码本' if first else '解锁密码本')
    if first:
        fill_and_submit('创建并进入', MASTER, MASTER)
    else:
        fill_and_submit('解锁', MASTER)
    wait_ui('我的账号')


def choose_document(filename=None):
    # DocumentsUI starts in Recent on a new AVD, then remembers each picker directory.
    # The emulator uses en-US. Always navigate to local Downloads for a new export.
    opened = False
    for _ in range(12):
        time.sleep(0.4)
        nodes = snapshot(documents=True)
        if not nodes:
            continue
        if filename:
            match = next((n for n in nodes if label(n).startswith(filename)), None)
            if match:
                tap(match)
                return
        downloads = next((n for n in nodes if label(n) == 'Downloads' and
                          (not opened or n.get('resource-id', '').endswith(':id/title'))), None)
        if not filename and downloads and not opened:
            save = next((n for n in nodes if label(n).lower() == 'save' and
                         n.get('enabled') == 'true'), None)
            if save:
                tap(save)
                return
        if downloads and opened:
            tap(downloads)
            opened = False
        elif not opened:
            drawer = next((n for n in nodes if label(n).lower() in
                           ('show roots', 'open navigation drawer', 'show navigation drawer')), None)
            if drawer:
                tap(drawer)
                opened = True
    raise RuntimeError('Could not select a local file using Android DocumentsUI')


def transfer():
    press('导入账号')
    fill_and_submit('选择文件并导入', FILE_PASSWORD)
    choose_document('DesktopVault')
    wait_ui('取消收藏 示例邮箱')
    wait_ui('取消收藏 演示密钥')
    print('PASS Android system picker, desktop encrypted import and favorites')
    press('导出全部账号')
    fill_and_submit('验证并导出', FILE_PASSWORD, FILE_PASSWORD, MASTER)
    choose_document()
    wait_ui('我的账号')
    shell('test', '-s', '/sdcard/Download/secret-vault.pvault')
    print('PASS Android system picker and encrypted export')
    press('导入账号')
    press('选择文件并导入')
    choose_document('BrowserAccounts')
    press('收藏 独立应用')
    nodes = wait_ui('取消收藏 独立应用')
    tap(next(n for n in nodes if label(n).startswith('独立应用')))
    press('查看密码')
    fill_and_submit('验证并查看', 'WrongMasterTest')
    wait_ui('密码不正确或加密数据已损坏。')
    fill_and_submit('验证并查看', MASTER)
    nodes = wait_ui('隐藏密码')
    assert available(nodes, '000042'), 'Imported password did not retain leading zeroes'
    print('PASS Android CSV import, favorite, wrong/correct master and password fidelity')


launch()
enter_vault(True)
print('PASS Android offline creation in a fresh profile')
shell('input', 'keyevent', 'KEYCODE_HOME')
time.sleep(2)
launch()
enter_vault(False)
print('PASS Android background lock and unlock')
shell('am', 'force-stop', APP)
launch()
enter_vault(False)
print('PASS Android cold restart and unlock')
transfer()

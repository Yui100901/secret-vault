"""Exercise the installed, offline WebView via Android accessibility. Do not log UI data."""
import os
import re
import subprocess
import time
import xml.etree.ElementTree as ET

APP = 'com.yui100901.secretvault'
assert os.environ.get('ANDROID_SERIAL') == 'emulator-5554'
assert os.environ.get('GITHUB_ACTIONS') == 'true'


def shell(*args):
    return subprocess.run(['adb', 'shell', *args], check=True, capture_output=True,
                          encoding='utf-8', timeout=25).stdout


def launch():
    shell('am', 'start', '-W', '-n', APP + '/.MainActivity')


def wait_ui(label):
    for _ in range(15):
        time.sleep(0.5)
        try:
            shell('uiautomator', 'dump', '/data/local/tmp/sv-ui.xml')
            tree = ET.fromstring(shell('cat', '/data/local/tmp/sv-ui.xml'))
            nodes = [n.attrib for n in tree.iter('node') if n.get('package') == APP]
            if any(label in (n.get('text'), n.get('content-desc')) for n in nodes):
                return nodes
        except (subprocess.CalledProcessError, ET.ParseError):
            continue
    raise RuntimeError('Expected installed UI step: ' + label)


def tap(node):
    x1, y1, x2, y2 = map(int, re.findall(r'\d+', node['bounds']))
    shell('input', 'tap', str((x1+x2)//2), str((y1+y2)//2))


def enter_vault(first):
    nodes = wait_ui('创建个人密码本' if first else '解锁密码本')
    fields = [n for n in nodes if n['class'] == 'android.widget.EditText']
    assert len(fields) == (2 if first else 1)
    for field in fields:
        tap(field)
        shell('input', 'text', 'AndroidTestOnly123')
    label = '创建并进入' if first else '解锁'
    node = next(n for n in nodes if label in (n.get('text'), n.get('content-desc')))
    tap(node)
    wait_ui('我的账号')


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

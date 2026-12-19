"""Exercise a disposable emulator through Android accessibility. Never log UI contents."""
import hmac
import os
import re
import subprocess
import time
import traceback
import xml.etree.ElementTree as ET

from residue import APP, check_storage

MASTER = 'AndroidTestOnly123'
FILE_PASSWORD = 'Synthetic-transfer-only-02'  # public fixture in tests/platform.rs
assert os.environ.get('ANDROID_SERIAL') == 'emulator-5554'
assert os.environ.get('SV_TEST_RUNNER') == 'github-hosted'


def shell(*args):
    return subprocess.run(['adb', 'shell', *args], check=True, capture_output=True,
                          encoding='utf-8', timeout=25).stdout


def launch():
    # Resume the existing activity after Home instead of opening another copy.
    shell('am', 'start', '-W', '--activity-single-top', '-n', APP + '/.MainActivity')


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


def center(node):
    x1, y1, x2, y2 = map(int, re.findall(r'\d+', node['bounds']))
    return (x1+x2)//2, (y1+y2)//2


def tap(node):
    x, y = center(node)
    shell('input', 'tap', str(x), str(y))


def press(title):
    tap(available(wait_ui(title), title))


def form_fields(nodes):
    return sorted((n for n in nodes if n['class'] == 'android.widget.EditText'
                   and '搜索' not in label(n)), key=lambda n: center(n)[1])


def fill_field(title, index, count, value):
    # WebView focus, validation errors and the TOTP preview can move controls.
    # Read fresh bounds and confirm the intended field before sending test data.
    for _ in range(4):
        fields = form_fields(wait_ui(title))
        if len(fields) != count:
            continue
        if fields[index].get('focused') == 'true':
            shell('input', 'text', value)
            return
        tap(fields[index])
    raise RuntimeError('Unable to focus the requested form field')


def fill_and_submit(title, *values):
    for i, value in enumerate(values):
        fill_field(title, i, len(values), value)
    press(title)


def enter_vault(first):
    wait_ui('创建个人密码本' if first else '解锁密码本')
    if first:
        fill_and_submit('创建并进入', MASTER, MASTER)
    else:
        fill_and_submit('解锁', MASTER)
    wait_ui('我的账号')


def background_lock():
    # Neither screen-off nor process death should satisfy the timeout check.
    pid = shell('pidof', APP).strip()
    timeout = shell('settings', 'get', 'system', 'screen_off_timeout').strip()
    shell('settings', 'put', 'system', 'screen_off_timeout', '120000')
    try:
        shell('input', 'keyevent', 'KEYCODE_HOME')
        time.sleep(2)
        launch()
        wait_ui('我的账号')
        print('PASS Android short background return keeps the vault open')
        shell('input', 'keyevent', 'KEYCODE_HOME')
        time.sleep(33)
        launch()
        assert pid and shell('pidof', APP).strip() == pid, 'Vault process restarted'
        enter_vault(False)
        print('PASS Android background lock and unlock after the default 30 seconds')
    finally:
        if timeout == 'null':
            shell('settings', 'delete', 'system', 'screen_off_timeout')
        else:
            shell('settings', 'put', 'system', 'screen_off_timeout', timeout)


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


def test_codes(start, finish):
    # Use the emulator clock and the public SHA-1 test vector from all.json.
    for step in range(start//30, finish//30+1):
        digest = hmac.digest(b'12345678901234567890', step.to_bytes(8, 'big'), 'sha1')
        offset = digest[-1] & 15
        value = int.from_bytes(digest[offset:offset+4], 'big') & 0x7fffffff
        yield f'{value % 1000000:06d}'


def copy_test_code():
    start = int(shell('date', '+%s')) - 1
    nodes = wait_ui('复制当前动态验证码')
    finish = int(shell('date', '+%s'))
    shown = {''.join(parts) for n in nodes
             for parts in re.findall(r'(?<!\d)(\d{3})\s?(\d{3})(?!\d)', label(n))}
    assert shown.intersection(test_codes(start, finish)), 'Incorrect TOTP'
    tap(available(nodes, '复制当前动态验证码'))
    return finish


# Only public transfer fixtures. Single-line HTML inputs strip the line
# break between two backup codes, so compare both codes in order.
DISCLOSURES = {
    'testAll': '  DEMO,"only"  ',
    'testKey': 'DEMO_KEY_NOT_REAL',
    'testSeed': 'GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ',
    'testCodes': '0012-0034\n0000-0002',
}


def open_example():
    nodes = wait_ui('取消收藏 示例邮箱')
    tap(next(n for n in nodes if label(n).startswith('示例邮箱')))


def check_paste(case, title):
    # Only on the isolated AVD. Leave the detail view after confirming that
    # the field is hidden, then paste into the app's own empty search field.
    masked = wait_ui('查看' + title)
    values = DISCLOSURES.values() if case == 'testAll' else [DISCLOSURES[case]]
    markers = [line.strip() for value in values for line in value.splitlines()]
    if (available(masked, '验证并复制') or available(masked, '隐藏' + title)
            or available(masked, '立即隐藏')
            or any(marker in node.get(attr, '') for node in masked
                   for attr in ('text', 'content-desc') for marker in markers)):
        print('FAIL Android disclosure', case, 'MASK')
        raise AssertionError('Sensitive content was not hidden')
    if case == 'testAll':
        # Request the password again on the same detail page. Navigating away
        # first would revoke the grant independently of the manual hide button.
        tap(available(masked, '查看密码'))
        try:
            prompt = wait_ui('验证并查看')
        except RuntimeError:
            print('FAIL Android disclosure', case, 'REAUTH')
            raise
        tap(available(prompt, '取消'))
        masked = wait_ui('返回列表')
    tap(available(masked, '返回列表'))
    nodes = wait_ui('我的账号')
    if available(nodes, '清空搜索'):
        raise RuntimeError('Expected an empty search field')
    tap(next(n for n in nodes if n['class'] == 'android.widget.EditText'))
    expected = {DISCLOSURES[case].replace('\n', sep) for sep in ('', ' ', '\n')}
    reason = 'EMPTY'
    for keys in [('keycombination', 'KEYCODE_CTRL_LEFT', 'KEYCODE_V'), ('keyevent', 'KEYCODE_PASTE')]:
        shell('input', *keys)
        time.sleep(0.5)
        nodes = snapshot()
        clear = available(nodes, '清空搜索')
        if not clear:
            continue
        # The password fixture has leading and trailing spaces. Do not use
        # label(), which strips them for matching control captions.
        matches = any((n.get('text') or n.get('content-desc') or '').removesuffix(', 搜索账号') in expected
                      for n in nodes if n['class'] == 'android.widget.EditText')
        tap(clear)
        if matches:
            open_example()
            return
        reason = 'MISMATCH'
        break
    print('FAIL Android disclosure', case, reason)
    raise AssertionError('Unexpected clipboard result')


def verify_disclosure(case, field):
    if case not in DISCLOSURES:
        raise ValueError('Unknown disclosure test')
    print('CHECK Android disclosure', case)
    # Let the instrumented test submit once, after the test runner is ready.
    title = '验证并查看'
    fill_field(title, 0, 1, MASTER)
    submit = available(wait_ui(title), title)
    x, y = center(submit)
    if x <= 0 or y <= 0 or submit.get('enabled') != 'true':
        raise RuntimeError('Submit control is not available')
    # A second process reads the mask without reusing the first WebView tree.
    # Require both runs to finish before even the earliest possible automatic
    # expiry. Use this same stricter bound for the 120-second account grant.
    # Only the first process receives the submit coordinates.
    start = time.monotonic()
    for params in [('-e', 'submitX', str(x), '-e', 'submitY', str(y)), ('-e', 'mode', 'mask')]:
        result = shell('uiautomator', 'runtest', '/data/local/tmp/disclosure.jar',
                       *params, '-c', 'qa.secretvault.VerifyDisclosure#' + case, '-s')
        if 'OK (1 test)' not in result:
            # Never print raw instrumentation output. Assertion markers come from
            # VerifyDisclosure and must be matched against this exact allowlist.
            marker = re.search(r'\bSV_DISCLOSURE_(SUBMIT|OPEN|CONTENT|COPY|REPROMPT|HIDE|HIDDEN|DEADLINE)\b',
                               result)
            print('FAIL Android disclosure', case, marker.group(1) if marker else 'RUNNER')
            raise RuntimeError('Authorized view or one-click copy failed')
    if time.monotonic() - start >= 15:
        print('FAIL Android disclosure', case, 'DEADLINE')
        raise AssertionError('Could not distinguish manual hide from expiry')
    check_paste(case, field)
    print('PASS Android disclosure and clipboard', case)


def verify_secrets():
    open_example()
    copy_test_code()
    wait_ui('查看密码')
    print('PASS Android live TOTP and direct copy without a master prompt')
    for title, case in [('应用专用密钥', 'testKey'), ('TOTP 原始密钥', 'testSeed'),
                        ('备用码 · 2 个', 'testCodes')]:
        press('查看' + title)
        fill_and_submit('验证并查看', 'WrongMasterTest')
        wait_ui('密码不正确或加密数据已损坏。')
        verify_disclosure(case, title)
        press('复制' + title)
        fill_and_submit('验证并复制', MASTER)
        wait_ui('查看' + title)
    print('PASS Android key, TOTP seed and backup code reauthentication')
    press('显示全部')
    verify_disclosure('testAll', '密码')
    press('返回列表')
    print('PASS account reveal, direct copy, hide and reauthentication')


def select_json():
    nodes = wait_ui('验证并导出')
    password = next(n for n in nodes if n['class'] == 'android.widget.EditText'
                    and '搜索' not in label(n))
    # Chromium WebView can map a single-select to a Button or expose only its label.
    selector = next((n for n in nodes if n['class'].endswith(('Spinner', 'ComboBox')) or
                     '.pvault' in label(n) or ('文件格式' in label(n) and
                     n.get('clickable') == 'true')), None)
    for attempt in range(3):
        if attempt == 0:
            if selector is None:
                continue
            tap(selector)
        elif attempt == 1:
            # Locate the center of the format control using two visible dialog anchors.
            # Both anchors scale with the emulator density and the viewport insets.
            header = available(nodes, '关闭') or available(nodes, '导出全部账号')
            if header is None:
                continue
            x, y = center(password)
            top = center(header)[1]
            shell('input', 'tap', str(x), str(round(top + (y - top) * 0.42)))
        else:
            # The select immediately precedes the first password in the HTML tab order.
            tap(password)
            shell('input', 'keycombination', 'KEYCODE_SHIFT_LEFT', 'KEYCODE_TAB')
            shell('input', 'keyevent', 'KEYCODE_DPAD_CENTER')
        time.sleep(0.4)
        options = snapshot()
        option = next((n for n in options if '明文 JSON' in label(n)), None)
        if option:
            tap(option)
        elif not available(options, '验证并导出'):
            # Some Android system dropdowns are outside the application's UI tree.
            shell('input', 'keyevent', 'KEYCODE_DPAD_DOWN', 'KEYCODE_ENTER')
        else:
            continue
        time.sleep(0.4)
        result = snapshot()
        if available(result, '验证并导出') and any(
                '任何拿到文件的人都能查看' in label(n) for n in result):
            return
        if not available(result, '验证并导出'):
            shell('input', 'keyevent', 'KEYCODE_BACK')
    # Only framework class names are safe diagnostics, never node values.
    classes = {n['class'] for n in nodes if n['class'].startswith('android.')}
    print('FAIL Android format selector classes', sorted(classes))
    raise RuntimeError('Format selector or plaintext warning missing')


def json_roundtrip():
    press('导出全部账号')
    select_json()
    fill_and_submit('验证并导出', MASTER)
    choose_document()
    wait_ui('我的账号')
    path = '/sdcard/Download/secret-vault.json'
    shell('test', '-s', path)
    # Only clear the just-created synthetic vault on this workflow's private AVD.
    name = subprocess.check_output(['adb', 'emu', 'avd', 'name'], encoding='utf8')
    assert name.splitlines()[0].strip() == 'vault-ci'
    check_storage(MASTER, FILE_PASSWORD)
    assert 'Success' in shell('pm', 'clear', APP)
    launch()
    enter_vault(True)
    press('导入账号')
    press('选择文件并导入')
    choose_document('secret-vault.json')
    wait_ui('取消收藏 示例邮箱')
    wait_ui('取消收藏 演示密钥')
    shell('rm', '-f', path)
    print('PASS Android plaintext JSON warning, export and empty-vault restore')


def quick_totp():
    # The AVD has no camera. Check the scan affordance, then enter a public RFC seed.
    name = 'quickotp89'
    press('添加动态码 (TOTP / 2FA / MFA)')
    wait_ui('扫描二维码')
    fill_field('保存账号', 1, 2, name)
    fill_field('保存账号', 0, 2, 'gezdgnbvgy3tqojqgezdgnbvgy3tqojq')
    for _ in range(6):
        nodes = wait_ui('保存账号')
        save = available(nodes, '保存账号')
        if save.get('enabled') == 'true':
            break
    else:
        raise RuntimeError('TOTP-only form was not ready to save')
    tap(save)
    nodes = wait_ui('查看TOTP 原始密钥')
    assert any(name in label(n) for n in nodes) and not available(nodes, '查看密码')
    print('PASS Android manual Base32 and standalone account name')
    start = copy_test_code()
    press('返回列表')
    # Paste only this synthetic account's code in the empty local search field.
    # This verifies the actual clipboard write without logging the clipboard or UI.
    nodes = wait_ui('我的账号')
    tap(next(n for n in nodes if n['class'] == 'android.widget.EditText'))
    for keys in [('keycombination', 'KEYCODE_CTRL_LEFT', 'KEYCODE_V'), ('keyevent', 'KEYCODE_PASTE')]:
        shell('input', *keys)
        time.sleep(0.5)
        nodes = snapshot()
        end = int(shell('date', '+%s'))
        if any(code in label(n) for n in nodes if n['class'] == 'android.widget.EditText'
               for code in test_codes(start, end)):
            break
    else:
        raise AssertionError('Incorrect copied TOTP')
    print('PASS Android verified current TOTP and clipboard')
    shell('am', 'force-stop', APP)
    launch()
    enter_vault(False)
    nodes = wait_ui('我的账号')
    tap(next(n for n in nodes if n['class'] == 'android.widget.EditText'))
    shell('input', 'text', name)
    nodes = wait_ui('收藏 ' + name)
    # The search EditText also contains the exact account name. Anchor the
    # click to the matching result row, below the search box.
    row_y = center(available(nodes, '收藏 ' + name))[1]
    result = min((n for n in nodes if n['class'] != 'android.widget.EditText'
                  and label(n).startswith(name)), key=lambda n: abs(center(n)[1] - row_y))
    tap(result)
    nodes = wait_ui('复制当前动态验证码')
    assert not available(nodes, '查看密码')
    copy_test_code()
    print('PASS Android TOTP-only creation, live code, clipboard and cold restart')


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


def csv_import():
    press('导入账号')
    press('选择文件并导入')
    choose_document('BrowserAccounts')
    press('确认导入')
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
press('从快照恢复整库')
wait_ui('选择并验证快照')
shell('input', 'keyevent', 'KEYCODE_BACK')
nodes = wait_ui('创建并进入')
assert not available(nodes, '选择并验证快照')
print('PASS Android Back dismisses first-run snapshot restore without leaving setup')
enter_vault(True)
print('PASS Android offline creation in a fresh profile')
background_lock()
shell('am', 'force-stop', APP)
launch()
enter_vault(False)
print('PASS Android cold restart and unlock')
press('导入账号')
wait_ui('选择文件并导入')
shell('input', 'keyevent', 'KEYCODE_BACK')
wait_ui('我的账号')
shell('input', 'keyevent', 'KEYCODE_BACK')
enter_vault(False)
print('PASS Android Back closes the import dialog, then locks from the account list')
transfer()

# Isolate each UI check. One failed control must not skip the remaining tests.
# Report only the stage and exception type, never UI text, credentials or paths.
failed = []
for check in (verify_secrets, csv_import, json_roundtrip, quick_totp):
    try:
        if check != verify_secrets:
            shell('am', 'force-stop', APP)
            launch()
            enter_vault(False)
        check()
    except Exception as exc:
        failed.append(check.__name__)
        lines = [f.lineno for f in traceback.extract_tb(exc.__traceback__) if f.filename == __file__]
        print('FAIL Android', check.__name__, type(exc).__name__, lines)
if failed:
    raise SystemExit(1)

# Also inspect the rebuilt vault after JSON import and a cold restart.
check_storage(MASTER, FILE_PASSWORD)

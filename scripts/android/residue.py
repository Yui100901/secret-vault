"""Check only the synthetic release APK's data on the disposable CI emulator."""
import base64
import io
import json
import os
from pathlib import Path
import subprocess
import tarfile
import time

APP = 'com.yui100901.secretvault'
SERIAL = 'emulator-5554'


def _adb(*args):
    return subprocess.run(['adb', '-s', SERIAL, *args], check=True,
                          capture_output=True, timeout=60).stdout


def _check_avd():
    # Never use an attached phone, a personal AVD or an ordinary workstation.
    if (os.environ.get('GITHUB_ACTIONS') != 'true' or
            os.environ.get('SV_TEST_RUNNER') != 'github-hosted' or
            os.environ.get('ANDROID_SERIAL') != SERIAL):
        raise RuntimeError('Requires the hosted emulator job')
    if (_adb('emu', 'avd', 'name').splitlines()[:1] != [b'vault-ci'] or
            _adb('shell', 'getprop', 'ro.kernel.qemu').strip() != b'1' or
            _adb('shell', 'getprop', 'ro.debuggable').strip() != b'1' or
            _adb('shell', 'id', '-u').strip() != b'2000'):
        raise RuntimeError('Expected the disposable debug OS with an ordinary shell')


def _switch_shell(mode, uid):
    _adb(mode)
    # The emulator may answer once on the old connection while adbd restarts.
    for _ in range(10):
        try:
            _adb('wait-for-device')
            if _adb('shell', 'id', '-u').strip() == uid:
                return
        except subprocess.CalledProcessError:
            pass
        time.sleep(0.5)
    raise RuntimeError('Unexpected emulator shell identity')


def _private_files():
    _check_avd()
    _adb('shell', 'am', 'force-stop', APP)
    # The release APK must stay non-debuggable. Use the test OS only to read
    # this package's directory. Do not extract files or publish the archive.
    try:
        _switch_shell('root', b'0')
        return _adb('shell', '-T', 'tar', '-C', '/data/user/0/' + APP, '-cf', '-', '.')
    finally:
        _switch_shell('unroot', b'2000')


def _markers(master, transfer):
    path = Path(__file__).resolve().parents[2] / 'crates/vault-core/tests/fixtures/transfer/all.json'
    item = json.loads(path.read_text(encoding='utf-8'))['entries'][0]
    values = [master, transfer, item['password'], item['keys'][0]['value'],
              item['totp']['secret'], item['sensitiveNote'],
              *(code['value'] for code in item['backupCodes'])]
    if not all(values):
        raise ValueError('Missing synthetic marker')
    return {pattern for value in values for pattern in (
        value.encode(), value.encode('utf-16-le'), base64.b64encode(value.encode()).rstrip(b'='),
        json.dumps(value, ensure_ascii=False)[1:-1].encode())}


def _scan(data, patterns):
    total = db = web = 0
    with tarfile.open(fileobj=io.BytesIO(data), mode='r:') as archive:
        for member in archive:
            if not member.isfile():
                continue
            with archive.extractfile(member) as stream:
                content = stream.read()
            if any(pattern in content for pattern in patterns):
                raise RuntimeError('Synthetic secret in Android private storage')
            total += 1
            if Path(member.name).name == 'vault.sqlite3' and content.startswith(b'SQLite format 3\0'):
                db += 1
            if 'app_webview' in Path(member.name).parts:
                web += 1
    if not db or not web:
        raise RuntimeError('Missing SQLite or WebView coverage')
    return total, db, web


def check_storage(master, transfer):
    total, db, web = _scan(_private_files(), _markers(master, transfer))
    print('PASS Android private storage', total, 'files,', db, 'databases,', web, 'WebView files')

import test from 'node:test'
import assert from 'node:assert/strict'
import { androidVersionCode, checkApk, checkRunner, checkSigner, checkUpgrade } from './apk.mjs'

const options = { identifier: 'example.vault', version: '1.2.3', abi: 'arm64-v8a', android: { minSdkVersion: 24, versionCode: 42 } }
const info = "package: name='example.vault' versionCode='42' versionName='1.2.3'\nsdkVersion:'24'\nnative-code: 'arm64-v8a'\n"
const manifest = 'A: android:allowBackup(0x01010280)=(type 0x12)0x0\n'

test('APK must match the expected app, version, ABI and privacy policy', () => {
  assert.equal(checkApk(info, manifest, options), 42)
  for (const bad of [
    info.replace('example.vault', 'another.app'),
    info.replace('1.2.3', '1.2.2'),
    info.replace('42', '0'),
    info.replace('42', '43'),
    info.replace('24', '21'),
    info.replace('arm64-v8a', 'x86_64'),
    info.trimEnd() + " 'x86_64'",
    info + 'application-debuggable',
  ]) assert.throws(() => checkApk(bad, manifest, options))
  for (const bad of ['', manifest.replace(')0x0', ')0x1'), manifest + 'android.permission.INTERNET']) {
    assert.throws(() => checkApk(info, bad, options))
  }
})

test('enforce the configured or semver-derived Tauri versionCode on the actual APK', () => {
  const derived = { ...options, android: { minSdkVersion: 24 } }
  assert.equal(checkApk(info.replace('42', '1002003'), manifest, derived), 1002003)
  assert.throws(() => checkApk(info, manifest, derived))
  assert.equal(androidVersionCode('0.12.0-rc.1', {}), 12000)
  assert.throws(() => androidVersionCode('1.0.0', { autoIncrementVersionCode: true }))
  for (const versionCode of [0, 1.2, '42', -1, 2100000001]) {
    assert.throws(() => androidVersionCode('1.0.0', { versionCode }))
  }
})

test('a signed upgrade must increase versionCode', () => {
  checkUpgrade(42, '0')
  checkUpgrade(42, '41')
  for (const previous of ['42', '43', '', 'abc', '4.1', '-1', undefined]) {
    assert.throws(() => checkUpgrade(42, previous))
  }
})

test('accept only the approved signing certificate', () => {
  const pin = 'aa'.repeat(32)
  const output = 'Signer #1 certificate SHA-256 digest: ' + pin
  checkSigner(output, pin.toUpperCase())
  for (const bad of ['', output + '\n' + output.replace('#1', '#2'), output.replace('aa', 'aa00')]) {
    assert.throws(() => checkSigner(bad, pin))
  }
  assert.throws(() => checkSigner(output, 'bb'.repeat(32)))
  assert.throws(() => checkSigner(output, undefined))
})

test('signing requires explicit approval and rejects PR or non-main CI runs', () => {
  const manual = {
    SV_SIGNING_APPROVED: 'yes', CI: 'true', GITHUB_ACTIONS: 'true',
    GITHUB_EVENT_NAME: 'workflow_dispatch', GITHUB_REF: 'refs/heads/main',
    GITHUB_REPOSITORY: 'Yui100901/secret-vault',
  }
  checkRunner(manual)
  for (const bad of [
    { SV_SIGNING_APPROVED: '' }, { GITHUB_EVENT_NAME: 'pull_request' },
    { GITHUB_EVENT_NAME: 'push' }, { GITHUB_REPOSITORY: 'other/fork' },
    { GITHUB_REF: 'refs/heads/dev' }, { GITHUB_ACTIONS: '' },
  ]) assert.throws(() => checkRunner({ ...manual, ...bad }))
})

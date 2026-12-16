import test from 'node:test'
import { spawnSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'
import assert from 'node:assert/strict'
import { androidVersionCode, checkApk, checkRunner, checkSigner, checkUpgrade } from './apk.mjs'

const options = { identifier: 'example.vault', version: '1.2.3', abi: 'arm64-v8a', android: { minSdkVersion: 24, versionCode: 42 } }
const info = "package: name='example.vault' versionCode='42' versionName='1.2.3'\nsdkVersion:'24'\nnative-code: 'arm64-v8a'\n"
const baselineManifest = 'A: android:allowBackup(0x01010280)=(type 0x12)0x0\n'
const manifest = baselineManifest + 'android.permission.CAMERA\nandroid.permission.USE_BIOMETRIC\nandroid.permission.USE_FINGERPRINT\n'

test('camera and biometric permissions are scoped to optional hardware, with no audio or gallery', () => {
  for (const value of ['CAMERA', 'USE_BIOMETRIC', 'USE_FINGERPRINT']) {
    assert.throws(() => checkApk(info, manifest.replace(value, ''), options))
  }
  for (const value of ['RECORD_AUDIO', 'READ_MEDIA_IMAGES', 'READ_MEDIA_VIDEO']) {
    assert.throws(() => checkApk(info, manifest + 'android.permission.' + value, options))
  }
  for (const value of ['camera', 'camera.autofocus', 'fingerprint']) {
    assert.throws(() => checkApk(info + `uses-feature: name='android.hardware.${value}'`, manifest, options))
    assert.throws(() => checkApk(info + `  uses-feature: name='android.hardware.${value}'`, manifest, options))
    assert.throws(() => checkApk(info + `  uses-implied-feature: name='android.hardware.${value}'`, manifest, options))
    assert.equal(checkApk(info + `uses-feature-not-required: name='android.hardware.${value}'`, manifest, options), 42)
  }
  assert.equal(checkApk(info, baselineManifest, { ...options, baseline: true }), 42)
  assert.throws(() => checkApk(info, baselineManifest + 'android.permission.INTERNET', { ...options, baseline: true }))
})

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

// Exercise the actual CLI with synthetic SDK output, without a Java installation or private keys.
test('verify signed downloads and actual upgrade pairs against independent records', {
  skip: process.platform === 'win32' && 'POSIX fixture executables',
}, t => {
  const dir = mkdtempSync(join(tmpdir(), 'sv-apk-pair-'))
  t.after(() => rmSync(dir, { recursive: true, force: true }))
  const sdk = join(dir, 'build-tools', '36.0.0')
  mkdirSync(sdk, { recursive: true })
  mkdirSync(join(dir, 'bin'))
  const tool = (path, body) => writeFileSync(path, '#!/bin/sh\nset -eu\n' + body, { mode: 0o700 })
  tool(join(sdk, 'zipalign'), 'test "$1" = -c')
  tool(join(dir, 'bin/java'), `
    test "$3" = verify
    case "$6" in
      */old.apk) pin=$OLD_PIN ;;
      */new.apk) pin=$NEW_PIN ;;
      *) exit 1 ;;
    esac
    echo "Signer #1 certificate SHA-256 digest: $pin"
  `)
  tool(join(sdk, 'aapt'), `
    if [ "$2" = xmltree ]; then
      echo 'A: android:allowBackup(0x01010280)=(type 0x12)0x0'
      case "$3" in
        */new.apk) echo 'android.permission.CAMERA android.permission.USE_BIOMETRIC android.permission.USE_FINGERPRINT' ;;
      esac
    else
      cat "$3"
    fi
  `)
  const config = name => JSON.parse(readFileSync(new URL('../../src-tauri/' + name, import.meta.url)))
  const { version, identifier, bundle } = config('tauri.conf.json')
  const android = { ...bundle.android, ...config('tauri.android.conf.json').bundle.android }
  const code = androidVersionCode(version, android)
  const fixture = (file, ver, counter) => {
    const data = `package: name='${identifier}' versionCode='${counter}' versionName='${ver}'
sdkVersion:'${android.minSdkVersion}'
native-code: 'arm64-v8a'
`
    writeFileSync(join(dir, file), data)
    return createHash('sha256').update(data).digest('hex')
  }
  const pin = '12'.repeat(32)
  const env = {
    ANDROID_HOME: dir, JAVA_HOME: dir, PATH: process.env.PATH, OLD_PIN: pin, NEW_PIN: pin,
    SV_ANDROID_CERT_SHA256: pin,
    SV_ANDROID_PREVIOUS_VERSION: '0.0.1', SV_ANDROID_PREVIOUS_VERSION_CODE: String(code - 1),
    SV_ANDROID_PREVIOUS_SHA256: fixture('old.apk', '0.0.1', code - 1),
    SV_ANDROID_SHA256: fixture('new.apk', version, code),
  }
  const cli = fileURLToPath(new URL('./sign.mjs', import.meta.url))
  const single = ['--verify', 'new.apk']
  const pair = ['--verify-upgrade', 'old.apk', 'new.apk']
  const verify = (args, overrides = {}) => spawnSync(process.execPath, [cli, ...args], {
    cwd: dir, env: { ...env, ...overrides }, encoding: 'utf8',
  })
  for (const args of [single, pair]) {
    const result = verify(args)
    assert.equal(result.status, 0, result.stderr)
    assert.equal(verify(args, { SV_ANDROID_SHA256: pin }).status, 1)
  }
  for (const invalid of [
    { SV_ANDROID_PREVIOUS_VERSION: '0.0.2' }, { SV_ANDROID_PREVIOUS_VERSION_CODE: '0' },
    { SV_ANDROID_PREVIOUS_SHA256: pin }, { OLD_PIN: '34'.repeat(32) }, { NEW_PIN: '34'.repeat(32) },
  ]) assert.equal(verify(pair, invalid).status, 1)
  assert.equal(verify(pair, {
    SV_ANDROID_PREVIOUS_SHA256: fixture('old.apk', '0.0.1', code),
    SV_ANDROID_PREVIOUS_VERSION_CODE: String(code),
  }).status, 1)
})

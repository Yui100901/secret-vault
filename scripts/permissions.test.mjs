// Check the tracked production settings without loading a WebView or a plugin.
// An installed application's effective permissions still require platform review.
import { readFileSync } from 'node:fs'
import { test } from 'node:test'
import assert from 'node:assert/strict'

const config = path => JSON.parse(readFileSync(new URL('../src-tauri/' + path, import.meta.url), 'utf8'))
const { app, build } = config('tauri.conf.json')

test('only the local main window has the vault command and event subscriptions', () => {
  assert.equal(build.frontendDist, '../dist')
  assert.deepEqual(app.windows.map(w => w.label), ['main'])
  const [main] = app.windows
  assert.equal(main.url ?? 'index.html', 'index.html')
  assert.equal(main.onNewWindow?.action ?? 'deny', 'deny')
  assert.equal(main.generalAutofillEnabled, false)
  assert.equal(app.withGlobalTauri ?? false, false)
  assert.deepEqual(app.security.capabilities, ['main'])
  const capability = config('capabilities/main.json')
  assert.equal(capability.identifier, 'main')
  assert.equal(capability.local ?? true, true)
  assert.equal(capability.remote, undefined)
  assert.deepEqual(capability.windows, ['main'])
  assert.deepEqual(capability.webviews ?? [], [])
  assert.deepEqual(capability.permissions.sort(), [
    'allow-vault', 'core:event:allow-listen', 'core:event:allow-unlisten',
  ])
})

test('production resources are local and connections are limited to Tauri IPC', () => {
  const { security } = app
  assert.equal(security.dangerousDisableAssetCspModification ?? false, false)
  assert.equal(security.assetProtocol?.enable ?? false, false)
  const directives = security.csp.split(';').map(rule => rule.trim().replace(/\s+/g, ' ')).filter(Boolean)
  assert.deepEqual(directives.sort(), [
    "base-uri 'none'", 'connect-src ipc: http://ipc.localhost', "default-src 'self'",
    "form-action 'none'", "frame-src 'none'", "img-src 'self' data:", "object-src 'none'",
    "script-src 'self'", "style-src 'self' 'unsafe-inline'",
  ])
})

test('platform bundles inherit the reviewed window, IPC policy and frontend', () => {
  for (const os of ['windows', 'linux', 'macos', 'android']) {
    const platform = config('tauri.' + os + '.conf.json')
    assert.equal(platform.app, undefined, os + ' has independent application settings')
    assert.equal(platform.build?.frontendDist, undefined, os + ' overrides packaged resources')
  }
})

test('Android leaves individual mismatches with BiometricPrompt and requires its bound cipher', () => {
  const device = readFileSync(new URL('android/VaultDevice.kt', import.meta.url), 'utf8')
  // AndroidX deliberately keeps the prompt open on an unrecognized scan. Only
  // terminal callbacks should reach the native bridge, even after many retries.
  assert.doesNotMatch(device, /override\s+fun\s+onAuthenticationFailed\s*\(/)
  assert.match(device, /BiometricPrompt\.ERROR_LOCKOUT\s*->\s*COOLDOWN/)
  assert.match(device, /BiometricPrompt\.ERROR_LOCKOUT_PERMANENT\s*->\s*CREDENTIAL_REQUIRED/)
  assert.match(device, /setAllowedAuthenticators\(BiometricManager\.Authenticators\.BIOMETRIC_STRONG\)/)
  assert.match(device, /result\.cryptoObject\?\.cipher !== cipher/)
})

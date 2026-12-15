import assert from 'node:assert/strict'
import { androidVersionCode, checkUpgrade } from './android/apk.mjs'

// Release commits use SemVer without build metadata. Compare numeric components
// numerically (0.10 follows 0.9), including numeric prerelease identifiers.
function parseVersion(version) {
  const match = /^(\d+\.\d+\.\d+)(?:-([a-zA-Z0-9-]+(?:\.[a-zA-Z0-9-]+)*))?$/.exec(version)
  assert(match, 'Invalid release version')
  const [, core, pre] = match
  const parts = core.split('.').concat(pre ? pre.split('.') : [])
  return parts.map(part => {
    if (/^\d+$/.test(part)) {
      assert(!/^0\d/.test(part), 'Unexpected leading zero in version ' + version)
      return BigInt(part)
    }
    return part
  })
}

function isLater(next, previous) {
  const a = parseVersion(next)
  const b = parseVersion(previous)
  for (let i = 0; i < Math.max(a.length, b.length); i++) {
    if (a[i] === b[i]) continue
    // A stable version follows all prereleases. For two prereleases with
    // matching prefixes, the one with extra identifiers comes later.
    if (a[i] === undefined) return i === 3
    if (b[i] === undefined) return i !== 3
    if (typeof a[i] !== typeof b[i]) return typeof a[i] === 'string'
    return a[i] > b[i]
  }
  return false
}

export function buildVersion(read) {
  const json = path => JSON.parse(read(path))
  const { version } = json('package.json')
  parseVersion(version)
  const config = json('src-tauri/tauri.conf.json')
  assert.equal(config.version, version, 'Tauri version mismatch')
  assert(config.identifier, 'Missing application identifier')
  const overlay = platform => {
    const path = 'src-tauri/tauri.' + platform + '.conf.json'
    const options = json(path)
    if ('version' in options) assert.equal(options.version, version, path + ' overrides version')
    if ('identifier' in options) assert.equal(options.identifier, config.identifier, path + ' overrides identifier')
    return options.bundle
  }
  overlay('linux')
  overlay('windows')
  const { bundleVersion } = overlay('macos').macOS
  assert.match(bundleVersion, /^[1-9]\d*$/, 'Invalid macOS bundleVersion')
  const versionCode = androidVersionCode(version, { ...config.bundle.android, ...overlay('android').android })
  for (const [name, dir, locks] of [
    ['secret-vault', 'src-tauri', ['src-tauri/Cargo.lock']],
    ['vault-core', 'crates/vault-core', ['Cargo.lock', 'src-tauri/Cargo.lock']],
  ]) {
    const pattern = new RegExp('^name = "' + name + '"\\r?\\nversion = "([^"]+)"', 'gm')
    for (const file of [dir + '/Cargo.toml', ...locks]) {
      const found = Array.from(read(file).matchAll(pattern), match => match[1])
      assert.deepEqual(found, [version], file + ' version mismatch: ' + name)
    }
  }
  return { version, bundleVersion, versionCode, identifier: config.identifier }
}

export function checkNextBuild(next, previous) {
  assert.equal(next.identifier, previous.identifier, 'Application identifier changed')
  assert(isLater(next.version, previous.version), 'Release version must increase')
  assert(BigInt(next.bundleVersion) > BigInt(previous.bundleVersion), 'macOS bundleVersion must increase')
  checkUpgrade(next.versionCode, String(previous.versionCode))
}

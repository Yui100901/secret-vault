// Verify the test packages made on each runner before publishing artifacts.
// This is an inventory of CI output. Production signatures have separate checks.
import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'
import { execFileSync } from 'node:child_process'
import { appendFileSync, lstatSync, readFileSync, readdirSync } from 'node:fs'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'

process.chdir(fileURLToPath(new URL('../', import.meta.url)))
const read = file => readFileSync(file, 'utf8')
const json = file => JSON.parse(read(file))
const { version } = json('package.json')
const { bundleVersion } = json('src-tauri/tauri.macos.conf.json').bundle.macOS
assert.match(version, /^\d+\.\d+\.\d+(-[A-Za-z0-9.-]+)?$/)
assert.equal(json('src-tauri/tauri.conf.json').version, version)
assert.match(bundleVersion, /^[1-9]\d*$/)
for (const [name, dir, locks] of [
  ['secret-vault', 'src-tauri', ['src-tauri/Cargo.lock']],
  ['vault-core', 'crates/vault-core', ['Cargo.lock', 'src-tauri/Cargo.lock']],
]) {
  const pattern = new RegExp('^name = "' + name + '"\\r?\\nversion = "([^"]+)"', 'm')
  for (const file of [dir + '/Cargo.toml', ...locks]) {
    assert.equal(read(file).match(pattern)?.[1], version, file + ' version mismatch: ' + name)
  }
}

const [commit, tree] = execFileSync('git', ['rev-parse', 'HEAD', 'HEAD^{tree}'],
  { encoding: 'utf8' }).trim().split(/\r?\n/)
const lines = [
  '### Secret Vault v' + version + ' · build evidence',
  'Commit `' + commit + '` · tree `' + tree + '` · macOS build ' + bundleVersion,
]
const platform = process.argv[2]
if (platform) {
  const platforms = {
    windows: ['windows-x64', ['-setup.exe'], 'unsigned'],
    linux: ['linux-amd64', ['.deb'], 'unsigned'],
    macos: ['macos-arm64', ['.app.zip', '.dmg'], 'ad hoc'],
    android: ['android-arm64-v8a', ['-test.apk'], 'temporary test key'],
  }
  assert(Object.hasOwn(platforms, platform))
  const [suffix, extensions, signing] = platforms[platform]
  const name = 'Secret-Vault-' + version + '-' + suffix
  const files = extensions.map(ext => name + ext)
  const manifest = (platform === 'macos' ? name : files[0]) + '.sha256'
  const dir = join('artifacts', platform, version, platform === 'android' ? 'arm64-v8a' : '')
  assert.deepEqual(readdirSync(dir).sort(), [...files, manifest].sort())
  const expected = read(join(dir, manifest)).trim().split(/\r?\n/)
  assert.equal(expected.length, files.length)
  lines.push('', '| Package | Bytes | SHA-256 | Signing mode |', '|---|---:|---|---|')
  for (const file of files) {
    const path = join(dir, file)
    const stat = lstatSync(path)
    assert(stat.isFile() && stat.size > 0)
    const hash = createHash('sha256').update(readFileSync(path)).digest('hex')
    assert(expected.includes(hash + '  ' + file), 'Manifest mismatch for ' + file)
    lines.push('| ' + file + ' | ' + stat.size + ' | `' + hash + '` | ' + signing + ' |')
  }
}
const report = lines.join('\n') + '\n'
console.log(report)
if (process.env.GITHUB_STEP_SUMMARY) appendFileSync(process.env.GITHUB_STEP_SUMMARY, report)

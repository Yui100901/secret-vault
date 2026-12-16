// Verify the test packages made on each runner before publishing artifacts.
// This is an inventory of CI output. Production signatures have separate checks.
import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'
import { execFileSync } from 'node:child_process'
import { appendFileSync, lstatSync, readFileSync, readdirSync } from 'node:fs'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { parseArgs } from 'node:util'
import { buildVersion, checkNextBuild } from './build-version.mjs'

process.chdir(fileURLToPath(new URL('../', import.meta.url)))
const read = file => readFileSync(file, 'utf8')
const { values, positionals } = parseArgs({
  options: { previous: { type: 'string' } },
  allowPositionals: true,
})
assert(positionals.length <= 1, 'Expected at most one platform')
const [platform] = positionals
const current = buildVersion(read)
const { version, bundleVersion, versionCode } = current
const git = (...args) => execFileSync('git', args, { encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'] })
const [commit, tree] = git('rev-parse', 'HEAD', 'HEAD^{tree}').trim().split(/\r?\n/)
const lines = [
  '### Secret Vault v' + version + ' · build evidence',
  'Commit `' + commit + '` · tree `' + tree + '` · macOS build ' + bundleVersion + ' · Android versionCode ' + versionCode,
]
if (values.previous !== undefined) {
  // Resolve once. Read only data from that commit, never run historical scripts.
  assert(values.previous, 'Expected a previous release ref')
  let sha
  try {
    sha = git('rev-parse', '--verify', '--quiet', '--end-of-options', values.previous + '^{commit}').trim()
  } catch {
    throw new Error('Previous release unavailable. Fetch the specified commit or tag before comparing builds.')
  }
  const previous = buildVersion(file => git('show', sha + ':' + file))
  checkNextBuild(current, previous)
  lines.push('Previous v' + previous.version + ' · commit `' + sha + '` · macOS build ' +
    previous.bundleVersion + ' · Android versionCode ' + previous.versionCode)
}
if (platform) {
  const platforms = {
    windows: ['windows-x64', ['-setup.exe', '-portable.zip'], 'unsigned'],
    linux: ['linux-amd64', ['.deb'], 'unsigned'],
    macos: ['macos-arm64', ['.app.zip', '.dmg'], 'ad hoc'],
    android: ['android-arm64-v8a', ['-test.apk'], 'temporary test key'],
  }
  assert(Object.hasOwn(platforms, platform))
  const [suffix, extensions, signing] = platforms[platform]
  const name = 'Secret-Vault-' + version + '-' + suffix
  const files = extensions.map(ext => name + ext)
  const manifests = (platform === 'macos' ? [name] : files).map(file => file + '.sha256')
  const dir = join('artifacts', platform, version, platform === 'android' ? 'arm64-v8a' : '')
  assert.deepEqual(readdirSync(dir).sort(), [...files, ...manifests].sort())
  lines.push('', '| Package | Bytes | SHA-256 | Signing mode |', '|---|---:|---|---|')
  for (const file of files) {
    const path = join(dir, file)
    const stat = lstatSync(path)
    assert(stat.isFile() && stat.size > 0)
    const hash = createHash('sha256').update(readFileSync(path)).digest('hex')
    const manifest = platform === 'macos' ? manifests[0] : file + '.sha256'
    const expected = read(join(dir, manifest)).trim().split(/\r?\n/)
    assert.equal(expected.length, platform === 'macos' ? files.length : 1)
    assert(expected.includes(hash + '  ' + file), 'Manifest mismatch for ' + file)
    lines.push('| ' + file + ' | ' + stat.size + ' | `' + hash + '` | ' + signing + ' |')
  }
}
const report = lines.join('\n') + '\n'
console.log(report)
if (process.env.GITHUB_STEP_SUMMARY) appendFileSync(process.env.GITHUB_STEP_SUMMARY, report)

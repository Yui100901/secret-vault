import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { copyFileSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, join } from 'node:path'
import test from 'node:test'
import { buildVersion, checkNextBuild } from './build-version.mjs'

function manifests(version, build) {
  const app = 'name = "secret-vault"\nversion = "' + version + '"\n'
  const core = 'name = "vault-core"\nversion = "' + version + '"\n'
  return {
    'package.json': JSON.stringify({ version }),
    'src-tauri/tauri.conf.json': JSON.stringify({ identifier: 'example.vault', version, bundle: {} }),
    'src-tauri/tauri.windows.conf.json': '{}',
    'src-tauri/tauri.linux.conf.json': '{}',
    'src-tauri/tauri.macos.conf.json': JSON.stringify({ bundle: { macOS: { bundleVersion: build } } }),
    'src-tauri/tauri.android.conf.json': '{"bundle":{"android":{"minSdkVersion":24}}}',
    'src-tauri/Cargo.toml': '[package]\n' + app,
    'crates/vault-core/Cargo.toml': '[package]\n' + core,
    'Cargo.lock': '[[package]]\n' + core,
    'src-tauri/Cargo.lock': '[[package]]\n' + app + '\n[[package]]\n' + core,
  }
}
const inspect = files => buildVersion(file => files[file])
const old = manifests('0.9.0', '9')
const current = manifests('0.10.0', '10')

test('check both manifests and lockfiles, platform overrides and application identity', () => {
  for (const file of ['src-tauri/tauri.conf.json', 'src-tauri/Cargo.toml', 'crates/vault-core/Cargo.toml',
    'Cargo.lock', 'src-tauri/Cargo.lock']) {
    assert.throws(() => inspect({ ...current, [file]: old[file] }), /version mismatch/)
  }
  const lock = 'src-tauri/Cargo.lock'
  assert.throws(() => inspect({ ...current, [lock]: current[lock] + current['Cargo.lock'] }), /vault-core/)
  assert.throws(() => inspect({ ...current, 'src-tauri/tauri.windows.conf.json': '{"version":"0.1.0"}' }), /overrides/)
  assert.throws(() => checkNextBuild({ ...inspect(current), identifier: 'other' }, inspect(old)), /identifier/)
})

test('marketing version, macOS build and Android versionCode must increase independently', () => {
  const previous = inspect(old)
  const next = inspect(current)
  checkNextBuild(next, previous)
  assert.throws(() => checkNextBuild({ ...next, version: '0.9.0' }, previous), /version must increase/)
  assert.throws(() => checkNextBuild({ ...next, bundleVersion: '9' }, previous), /bundleVersion/)
  assert.throws(() => checkNextBuild({ ...next, versionCode: 9000 }, previous), /versionCode/)
  const android = 'src-tauri/tauri.android.conf.json'
  const override = inspect({ ...old, [android]: '{"bundle":{"android":{"versionCode":12500}}}' })
  assert.throws(() => checkNextBuild(next, override), /versionCode/)
  checkNextBuild(next, { ...previous, version: '0.10.0-rc.1' })
  assert.throws(() => checkNextBuild({ ...next, version: '0.9.0-rc.1' }, previous), /version must increase/)
})

test('compare a local release tag without executing checked-in code from that tag', t => {
  const cwd = mkdtempSync(join(tmpdir(), 'sv-version-'))
  t.after(() => rmSync(cwd, { recursive: true, force: true }))
  const git = (...args) => execFileSync('git', args, { cwd })
  const save = files => {
    for (const [name, text] of Object.entries(files)) {
      const file = join(cwd, name)
      mkdirSync(dirname(file), { recursive: true })
      writeFileSync(file, text)
    }
  }
  git('init', '--quiet')
  save({ ...old, 'scripts/check-build.mjs': 'throw new Error("untrusted")' })
  git('add', '.')
  git('-c', 'user.email=test@example.invalid', '-c', 'user.name=Test', '-c', 'commit.gpgsign=false', 'commit', '-qm', 'baseline')
  git('tag', 'v0.9.0')
  save(current)
  mkdirSync(join(cwd, 'scripts/android'))
  for (const path of ['android/apk.mjs', 'build-version.mjs', 'check-build.mjs']) {
    copyFileSync(new URL(path, import.meta.url), join(cwd, 'scripts', path))
  }
  const run = ref => execFileSync(process.execPath, ['scripts/check-build.mjs', '--previous', ref], {
    cwd, env: { ...process.env, GITHUB_STEP_SUMMARY: '' }, encoding: 'utf8', stdio: 'pipe',
  })
  assert.match(run('v0.9.0'), /macOS build 10 · Android versionCode 10000\nPrevious v0\.9\.0/)
  assert.throws(() => run('missing-tag'), /Previous release unavailable/)
})

// Build the native installer through the locked project CLI. No signing keys required.
import { createHash } from 'node:crypto'
import { spawnSync } from 'node:child_process'
import { readFileSync, writeFileSync, mkdirSync, copyFileSync, rmSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { packagePortable } from './portable.mjs'

if (process.argv.slice(2).some(arg => !['--with-baseline'].includes(arg)) ||
    process.env.SV_SIGNING_APPROVED || process.env.SV_ANDROID_STORE_PASSWORD || process.env.SV_ANDROID_KEY_PASSWORD) {
  throw new Error('Use the separate release signer. Never provide signing credentials to a build.')
}

const root = fileURLToPath(new URL('../../', import.meta.url))
const read = path => readFileSync(join(root, path), 'utf8')
const config = JSON.parse(read('src-tauri/tauri.conf.json'))
const { version, productName } = config
const cargoVersion = /^version\s*=\s*"([^"]+)"/m.exec(read('src-tauri/Cargo.toml'))?.[1]
if (version !== JSON.parse(read('package.json')).version || version !== cargoVersion) {
  throw new Error('Version mismatch between package.json, tauri.conf.json and Cargo.toml')
}
if (process.platform !== 'win32' || process.arch !== 'x64') {
  throw new Error('Run this build on Windows using x64 Node.js')
}

const target = 'x86_64-pc-windows-msvc'
const targetDir = resolve(root, process.env.CARGO_TARGET_DIR || 'src-tauri/target')
const cli = join(root, 'node_modules/@tauri-apps/cli/tauri.js')
const installerDir = join(targetDir, target, 'release/bundle/nsis')
const build = (tag, override) => {
  const output = join(installerDir, productName + '_' + tag + '_x64-setup.exe')
  rmSync(output, { force: true }) // Never publish stale output from an earlier run.
  const args = [cli, 'build', '--target', target, '--bundles', 'nsis']
  if (override) args.push('--config', override)
  const result = spawnSync(process.execPath, [...args, '--', '--locked'], {
    cwd: root, stdio: 'inherit', env: { ...process.env, CARGO_TARGET_DIR: targetDir },
  })
  if (result.error) throw result.error
  if (result.status !== 0) throw new Error('Windows installer build failed')
  return output
}

// CI creates a genuine lower-version NSIS package solely to exercise upgrades.
// Keep it outside the user-facing artifact and always build the real version last.
if (process.argv.includes('--with-baseline')) {
  const scratch = join(targetDir, 'installer-test')
  mkdirSync(scratch, { recursive: true })
  const override = join(scratch, 'baseline.json')
  writeFileSync(override, JSON.stringify({ version: '0.0.0' }))
  copyFileSync(build('0.0.0', override), join(scratch, 'baseline.exe'))
}

const output = build(version)
const prefix = 'Secret-Vault-' + version + '-windows-x64'
const destination = join(root, 'artifacts/windows', version)
mkdirSync(destination, { recursive: true })
const file = join(destination, prefix + '-setup.exe')
copyFileSync(output, file)
packagePortable(file, join(destination, prefix + '-portable.zip'))
function checksum(suffix) {
  const name = prefix + suffix
  const path = join(destination, name)
  const hash = createHash('sha256').update(readFileSync(path)).digest('hex')
  writeFileSync(path + '.sha256', hash + '  ' + name + '\n', 'ascii')
  console.log(name, 'SHA-256', hash)
  return hash
}
const hash = checksum('-setup.exe')
const portableHash = checksum('-portable.zip')
if (process.env.GITHUB_OUTPUT) {
  writeFileSync(process.env.GITHUB_OUTPUT,
    `version=${version}\nsha256=${hash}\nportable_sha256=${portableHash}\n`, { flag: 'a' })
}

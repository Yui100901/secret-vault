// Generate the Gradle project from the locked Tauri CLI. Only this overlay is tracked.
import { createHash, randomBytes } from 'node:crypto'
import { execFileSync } from 'node:child_process'
import {
  cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync,
} from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { checkApk } from './apk.mjs'

if (process.argv.slice(2).some(arg => !['--prepare', '--emulator'].includes(arg)) ||
    process.env.SV_SIGNING_APPROVED || process.env.SV_ANDROID_STORE_PASSWORD || process.env.SV_ANDROID_KEY_PASSWORD) {
  throw new Error('Use the separate release signer. Never provide signing credentials to a build.')
}

const root = fileURLToPath(new URL('../../', import.meta.url))
process.chdir(root)
const read = path => readFileSync(path, 'utf8')
const { identifier, version, bundle } = JSON.parse(read('src-tauri/tauri.conf.json'))
const android = { ...bundle.android, ...JSON.parse(read('src-tauri/tauri.android.conf.json')).bundle.android }
if (version !== JSON.parse(read('package.json')).version) throw new Error('Update the Android version')
const x86 = process.argv.includes('--emulator')
const target = x86 ? 'x86_64' : 'aarch64'
const abi = x86 ? 'x86_64' : 'arm64-v8a'
const app = 'src-tauri/gen/android/app'
const main = join(app, 'src/main')
const scratch = mkdtempSync(join(tmpdir(), 'sv-android-'))
const run = (bin, args, env = process.env) => execFileSync(bin, args, { env, stdio: 'inherit' })
const tauri = (...args) => run(process.execPath, ['node_modules/@tauri-apps/cli/tauri.js', ...args])

function prepare() {
  tauri('android', 'init', '--ci', '--skip-targets-install')
  const kotlin = join(main, 'java', ...identifier.split('.'))
  for (const file of ['MainActivity.kt', 'VaultAutofill.kt', 'VaultDocumentsPlugin.kt', 'VaultDevice.kt', 'VaultScanner.kt']) {
    cpSync(join('scripts/android', file), join(kotlin, file))
  }
  const gradlePath = join(app, 'build.gradle.kts')
  const gradle = read(gradlePath)
  const dependencies = [
    'androidx.biometric:biometric:1.1.0',
    'androidx.camera:camera-camera2:1.4.2',
    'androidx.camera:camera-lifecycle:1.4.2',
    'androidx.camera:camera-view:1.4.2',
  ].map(dep => `    implementation("${dep}")`).join('\n')
  if (!gradle.includes(dependencies)) {
    writeFileSync(gradlePath, gradle + `\ndependencies {\n${dependencies}\n}\n`)
  }
  const manifestPath = join(main, 'AndroidManifest.xml')
  let manifest = read(manifestPath)
  if (!manifest.includes('android:allowBackup="false"')) {
    if (!manifest.includes('<application') || !manifest.includes('<activity')) {
      throw new Error('Unexpected Android manifest template')
    }
    manifest = manifest
      .replace(/\s*<uses-permission android:name="android.permission.INTERNET"\s*\/>/, '')
      .replace('<application', `<application
        android:allowBackup="false"
        android:fullBackupContent="@xml/backup_rules"
        android:dataExtractionRules="@xml/data_extraction_rules"`)
      .replace('<activity', '<activity android:windowSoftInputMode="adjustResize"')
  }
  if (!manifest.includes('android.permission.CAMERA')) {
    manifest = manifest.replace('<application', `<uses-permission android:name="android.permission.CAMERA" />
    <uses-feature android:name="android.hardware.camera" android:required="false" />
    <uses-feature android:name="android.hardware.camera.autofocus" android:required="false" />
    <uses-feature android:name="android.hardware.fingerprint" android:required="false" />
    <application`)
  }
  writeFileSync(manifestPath, manifest)
  // Only dev builds can reach the local development server. Drop transitive grants in release.
  for (const kind of ['debug', 'release']) {
    const dir = join(app, 'src', kind)
    mkdirSync(dir, { recursive: true })
    writeFileSync(join(dir, 'AndroidManifest.xml'), `<manifest xmlns:android="http://schemas.android.com/apk/res/android" xmlns:tools="http://schemas.android.com/tools">
  <uses-permission android:name="android.permission.INTERNET" ${kind === 'release' ? 'tools:node="remove"' : ''} />
</manifest>
`)
  }
  // Explicitly exclude credential- and device-protected files from backup and device transfer.
  const exclusions = ['root', 'file', 'database', 'sharedpref', 'external',
    'device_root', 'device_file', 'device_database', 'device_sharedpref']
    .map(domain => `<exclude domain="${domain}" path="." />`).join('\n')
  writeFileSync(join(main, 'res/xml/backup_rules.xml'), `<full-backup-content>${exclusions}</full-backup-content>`)
  writeFileSync(join(main, 'res/xml/data_extraction_rules.xml'), `<data-extraction-rules>
    <cloud-backup>${exclusions}</cloud-backup>
    <device-transfer>${exclusions}</device-transfer>
</data-extraction-rules>`)
  writeFileSync(join(app, 'vault.pro'), `-keep class ${identifier}.** { *; }\n`)
  tauri('icon', 'src-tauri/app-icon.svg', '-o', join(scratch, 'icons'))
  cpSync(join(scratch, 'icons/android'), join(main, 'res'), { recursive: true })
}

function build() {
  const sdk = process.env.ANDROID_HOME
  if (!sdk) throw new Error('Set ANDROID_HOME to the Android SDK')
  const tools = join(sdk, 'build-tools', '36.0.0')
  const exe = name => join(tools, name + (process.platform === 'win32' ? '.exe' : ''))
  const outputs = join(app, 'build/outputs/apk')
  rmSync(outputs, { recursive: true, force: true })
  tauri('android', 'build', '--ci', '--apk', '--target', target, '--', '--locked')
  const candidates = readdirSync(outputs, { recursive: true }).filter(p => p.endsWith('-release-unsigned.apk'))
  if (candidates.length !== 1) throw new Error('Expected one unsigned release APK')
  const unsigned = join(outputs, candidates[0])
  const name = `Secret-Vault-${version}-android-${abi}-test.apk`
  const dest = join('artifacts/android', version, abi)
  mkdirSync(dest, { recursive: true })
  const apk = join(dest, name)
  const key = join(scratch, 'test.p12')
  const env = { ...process.env, SV_TEST_PASS: randomBytes(32).toString('hex') }
  const signer = ['-jar', join(tools, 'lib/apksigner.jar')]
  run('keytool', ['-genkeypair', '-keystore', key, '-storetype', 'PKCS12', '-alias', 'test',
    '-storepass:env', 'SV_TEST_PASS', '-keyalg', 'RSA', '-keysize', '3072', '-validity', '365',
    '-dname', 'CN=Secret Vault temporary test build'], env)
  // Distribute a self-contained APK. No incremental-install .idsig sidecar.
  run('java', [...signer, 'sign', '--ks', key, '--ks-pass', 'env:SV_TEST_PASS',
    '--v4-signing-enabled', 'false', '--out', apk, unsigned], env)
  run('java', [...signer, 'verify', '--verbose', '--print-certs', apk])
  run(exe('zipalign'), ['-c', '-P', '16', '4', apk])
  const dump = (...args) => execFileSync(exe('aapt'), ['dump', ...args], { encoding: 'utf8' })
  const info = dump('badging', apk)
  const manifest = dump('xmltree', apk, 'AndroidManifest.xml')
  const code = checkApk(info, manifest, { identifier, version, android, abi })
  const original = readFileSync(unsigned)
  const unsignedHash = createHash('sha256').update(original).digest('hex')
  console.log('Unsigned APK for separate review', unsigned, 'versionCode', code, 'SHA-256', unsignedHash)
  const hash = createHash('sha256').update(readFileSync(apk)).digest('hex')
  writeFileSync(apk + '.sha256', hash + '  ' + name + '\n', 'ascii')
  console.log('Verified test APK', name, 'SHA-256', hash)
  if (process.env.GITHUB_OUTPUT) {
    writeFileSync(process.env.GITHUB_OUTPUT, `name=${name}\napk=${apk}\nhash=${hash}\n`, { flag: 'a' })
    if (!x86) {
      // Keep the signing input out of both the test package and the signed output.
      const dir = 'artifacts/signing-input/android'
      mkdirSync(dir, { recursive: true })
      writeFileSync(join(dir, 'arm64-release-unsigned.apk'), original, { flag: 'wx' })
      writeFileSync(process.env.GITHUB_OUTPUT, `unsigned_hash=${unsignedHash}\n`, { flag: 'a' })
    }
  }
}

try {
  prepare()
  if (!process.argv.includes('--prepare')) build()
} finally {
  rmSync(scratch, { recursive: true, force: true })
}

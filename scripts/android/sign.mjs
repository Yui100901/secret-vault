// Manual post-build signing only. No Gradle, npm or project build runs with credentials.
import { spawnSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import {
  copyFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, realpathSync, renameSync,
  rmdirSync, statSync, unlinkSync, writeFileSync,
} from 'node:fs'
import { isAbsolute, join, relative, resolve, sep } from 'node:path'
import { tmpdir } from 'node:os'
import { fileURLToPath } from 'node:url'
import { checkApk, checkRunner, checkSigner, checkUpgrade } from './apk.mjs'

const root = realpathSync(fileURLToPath(new URL('../../', import.meta.url)))
const digest = bytes => createHash('sha256').update(bytes).digest('hex')
const read = path => JSON.parse(readFileSync(join(root, path), 'utf8'))
const { identifier, version, bundle } = read('src-tauri/tauri.conf.json')
const android = { ...bundle.android, ...read('src-tauri/tauri.android.conf.json').bundle.android }
const abi = 'arm64-v8a'
const env = process.env
const tools = join(env.ANDROID_HOME || '', 'build-tools', '36.0.0')
const suffix = process.platform === 'win32' ? '.exe' : ''
const java = name => join(env.JAVA_HOME, 'bin', name + suffix)
const sdk = name => join(tools, name + suffix)
const signer = ['-jar', join(tools, 'lib/apksigner.jar')]
const previous = env.SV_ANDROID_PREVIOUS_VERSION_CODE
const fingerprint = env.SV_ANDROID_CERT_SHA256?.toLowerCase()
const credentials = {
  SV_ANDROID_STORE_PASSWORD: env.SV_ANDROID_STORE_PASSWORD,
  SV_ANDROID_KEY_PASSWORD: env.SV_ANDROID_KEY_PASSWORD,
}
delete env.SV_ANDROID_STORE_PASSWORD
delete env.SV_ANDROID_KEY_PASSWORD

function run(bin, args, passwords = {}, cwd) {
  const result = spawnSync(bin, args, { cwd, env: { ...env, ...passwords } })
  // Never echo child process errors, keystore paths, aliases or password values.
  if (result.status !== 0) throw new Error('Signing tool or package verification failed')
  return result.stdout
}

function discardStage(stage, files) {
  // Delete only files created here. A forced recursive rm can silently skip
  // Windows paths that cannot be represented in the active code page.
  for (const name of files) {
    try {
      unlinkSync(join(stage, name))
    } catch (error) {
      if (error.code !== 'ENOENT') throw error
    }
  }
  rmdirSync(stage)
}

function metadata(apk) {
  // Windows aapt cannot reliably decode non-ASCII command-line paths. Use an
  // isolated working directory and an ASCII relative name even if TEMP is CJK.
  const stage = process.platform === 'win32' && /[^\x20-\x7e]/.test(apk)
    ? mkdtempSync(join(tmpdir(), 'sv-inspect-')) : undefined
  try {
    const name = stage ? 'input.apk' : apk
    if (stage) copyFileSync(apk, join(stage, name))
    const dump = args => run(sdk('aapt'), ['dump', ...args], {}, stage).toString()
    return [dump(['badging', name]), dump(['xmltree', name, 'AndroidManifest.xml'])]
  } finally {
    if (stage) discardStage(stage, ['input.apk'])
  }
}

function inspect(apk, baseline = false) {
  run(sdk('zipalign'), ['-c', '-P', '16', '4', apk])
  const [info, manifest] = metadata(apk)
  // Historical APKs may use an explicit versionCode. Compare to the trusted
  // release record, not the current checkout's counter or the download's name.
  const expected = baseline ? {
    version: env.SV_ANDROID_PREVIOUS_VERSION,
    android: { ...android, versionCode: Number(previous) },
  } : { version, android }
  const code = checkApk(info, manifest, { identifier, abi, baseline, ...expected })
  if (!baseline) checkUpgrade(code, previous)
  return { code, version: expected.version }
}

function verify(apk, { baseline = false, downloaded = false } = {}) {
  apk = resolve(apk)
  const hash = digest(readFileSync(apk))
  if (downloaded) {
    const reviewed = baseline ? env.SV_ANDROID_PREVIOUS_SHA256 : env.SV_ANDROID_SHA256
    if (hash !== reviewed?.toLowerCase()) throw new Error('APK does not match the reviewed signed digest')
  }
  const signature = run(java('java'), [...signer, 'verify', '--verbose', '--print-certs', apk])
  checkSigner(signature.toString(), fingerprint)
  const { code, version: checkedVersion } = inspect(apk, baseline)
  console.log(identifier, checkedVersion, 'versionCode', code, 'certificate SHA-256', fingerprint, 'APK SHA-256', hash)
  return hash
}

function sign(input) {
  checkRunner(env)
  if (!input.endsWith('-release-unsigned.apk') || !isAbsolute(env.SV_ANDROID_KEYSTORE || '') ||
      !env.SV_ANDROID_ALIAS || !credentials.SV_ANDROID_STORE_PASSWORD || !credentials.SV_ANDROID_KEY_PASSWORD ||
      !/^[a-f\d]{64}$/i.test(env.SV_UNSIGNED_SHA256)) {
    throw new Error('Missing unsigned input or signing settings')
  }
  const keystore = realpathSync(env.SV_ANDROID_KEYSTORE)
  const location = relative(root, keystore)
  if ((!isAbsolute(location) && !location.startsWith('..' + sep)) || !statSync(keystore).isFile()) {
    throw new Error('Provide a private keystore outside the checkout')
  }
  const folder = join(root, 'artifacts/stable/android')
  const destination = join(folder, version)
  if (existsSync(destination)) throw new Error('Stable output already exists')
  mkdirSync(folder, { recursive: true })
  const stage = mkdtempSync(join(folder, '.sign-'))
  const name = `Secret-Vault-${version}-android-${abi}.apk`
  try {
    const unsigned = join(stage, 'unsigned.apk')
    copyFileSync(input, unsigned)
    if (digest(readFileSync(unsigned)) !== env.SV_UNSIGNED_SHA256.toLowerCase()) {
      throw new Error('APK differs from the approved unsigned build')
    }
    inspect(unsigned)
    const cert = run(java('keytool'), ['-exportcert', '-keystore', keystore,
      '-alias', env.SV_ANDROID_ALIAS, '-storepass:env', 'SV_ANDROID_STORE_PASSWORD'],
    { SV_ANDROID_STORE_PASSWORD: credentials.SV_ANDROID_STORE_PASSWORD })
    if (digest(cert) !== fingerprint) throw new Error('Unexpected keystore identity')
    const apk = join(stage, name)
    run(java('java'), [...signer, 'sign', '--ks', keystore, '--ks-key-alias', env.SV_ANDROID_ALIAS,
      '--ks-pass', 'env:SV_ANDROID_STORE_PASSWORD', '--key-pass', 'env:SV_ANDROID_KEY_PASSWORD',
      '--v4-signing-enabled', 'false', '--out', apk, unsigned], credentials)
    unlinkSync(unsigned)
    const hash = verify(apk)
    writeFileSync(apk + '.sha256', hash + '  ' + name + '\n', 'ascii')
    renameSync(stage, destination)
  } finally {
    if (existsSync(stage)) discardStage(stage, ['unsigned.apk', name, name + '.sha256'])
  }
}

try {
  if (!isAbsolute(env.ANDROID_HOME || '') || !isAbsolute(env.JAVA_HOME || '') ||
      !/^[a-f\d]{64}$/.test(fingerprint) || identifier !== 'com.yui100901.secretvault' ||
      version !== read('package.json').version) {
    throw new Error('Invalid tool or release settings')
  }
  if (process.argv.length === 5 && process.argv[2] === '--verify-upgrade') {
    verify(process.argv[3], { baseline: true, downloaded: true })
    verify(process.argv[4], { downloaded: true })
    console.log('PASS signed APK upgrade pair, same publisher and increasing versionCode')
  } else if (process.argv.length === 4 && process.argv[2] === '--verify') {
    verify(process.argv[3], { downloaded: true })
  } else if (process.argv.length === 3) sign(process.argv[2])
  else throw new Error('Expected unsigned.apk, --verify signed.apk or --verify-upgrade old.apk new.apk')
} catch (error) {
  console.error(error.code ? 'Cannot access signing inputs or output' : error.message)
  process.exitCode = 1
}

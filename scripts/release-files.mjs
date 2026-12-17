// Offline cross-platform inventory. It consumes reviewed hashes, not signing
// keys. Signature, version metadata and installation checks happen upstream.
import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'
import { createReadStream, lstatSync, readFileSync, readdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { buildVersion } from './build-version.mjs'

export function packageNames(version) {
  return [
    'android-arm64-v8a.apk',
    'linux-amd64.deb',
    'macos-arm64.app.zip',
    'macos-arm64.dmg',
    'windows-x64-portable.zip',
    'windows-x64-setup.exe',
  ].map(name => 'Secret-Vault-' + version + '-' + name)
}

function checkFile(path) {
  const stat = lstatSync(path)
  assert(stat.isFile() && stat.size > 0, 'Expected a nonempty regular file: ' + path)
}

function reviewedLines(path) {
  checkFile(path)
  // Each original manifest has one line per package, including both Mac files.
  const lines = readFileSync(path, 'utf8').replace(/\r?\n$/, '').split(/\r?\n/)
  assert(lines.every(line => /^[a-f0-9]{64}  Secret-Vault-[\w.-]+$/.test(line)), 'Invalid checksum file: ' + path)
  return lines
}

export async function checkFiles(version, mode, dir, references) {
  const write = mode === '--write'
  assert(dir && (write ? references.length > 0 : mode === '--verify' && references.length <= 1),
    'Use --write DIR REVIEWED.sha256 ... or --verify DIR [SHA256_OF_SHA256SUMS]')
  assert(lstatSync(dir).isDirectory(), 'Select a directory, not a symlink')
  const names = packageNames(version)
  const manifest = join(dir, 'SHA256SUMS')
  const expected = write ? names : [...names, 'SHA256SUMS'].sort()
  assert.deepEqual(readdirSync(dir).sort(), expected, 'Unexpected release inventory')
  const lines = []
  for (const name of names) {
    const path = join(dir, name)
    checkFile(path)
    const hash = createHash('sha256')
    for await (const chunk of createReadStream(path)) hash.update(chunk)
    lines.push(hash.digest('hex') + '  ' + name)
  }
  const contents = lines.join('\n') + '\n'
  const digest = createHash('sha256').update(contents).digest('hex')
  if (write) {
    const reviewed = references.flatMap(reviewedLines)
    assert.deepEqual(reviewed.sort(), [...lines].sort(), 'Packages differ from the reviewed checksums')
    writeFileSync(manifest, contents, { flag: 'wx' })
  } else {
    checkFile(manifest)
    assert(readFileSync(manifest).equals(Buffer.from(contents)), 'SHA256SUMS differs from the release files')
    if (references.length) assert.equal(digest, references[0].toLowerCase(), 'Unexpected SHA256SUMS digest')
  }
  return digest
}

if (import.meta.main) {
  const { version } = buildVersion(file => readFileSync(new URL('../' + file, import.meta.url), 'utf8'))
  const [mode, dir, ...references] = process.argv.slice(2)
  const digest = await checkFiles(version, mode, dir, references)
  console.log('v' + version + ' · ' + packageNames(version).length + ' packages · SHA256SUMS SHA-256 ' + digest)
}

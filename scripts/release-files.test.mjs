import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'
import {
  appendFileSync, mkdirSync, mkdtempSync, readFileSync, renameSync, rmSync, symlinkSync, writeFileSync,
} from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import test from 'node:test'
import { checkFiles, packageNames } from './release-files.mjs'

const version = '1.0.0'
const sha256 = bytes => createHash('sha256').update(bytes).digest('hex')

function example(t) {
  const root = mkdtempSync(join(tmpdir(), 'sv-inventory-'))
  t.after(() => rmSync(root, { force: true, recursive: true }))
  const dir = join(root, 'files')
  mkdirSync(dir)
  const files = packageNames(version)
  const refs = new Set()
  for (const file of files) {
    writeFileSync(join(dir, file), file)
    const ref = join(root, file.includes('-macos-') ? 'mac.sha256' : file + '.sha256')
    appendFileSync(ref, sha256(file) + '  ' + file + '\r\n')
    refs.add(ref)
  }
  return {
    dir, root, files, refs: [...refs], sums: join(dir, 'SHA256SUMS'),
    write: () => checkFiles(version, '--write', dir, [...refs].reverse()),
    verify: (...args) => checkFiles(version, '--verify', dir, args),
  }
}

test('all six release assets in the bilingual instructions match the inventory', () => {
  const notes = readFileSync(new URL('../docs/release-1.0.md', import.meta.url), 'utf8')
  assert.deepEqual([...notes.matchAll(/`(Secret-Vault-1\.0\.0-[\w.-]+)`/g)].map(m => m[1]).sort(), packageNames(version))
  assert.match(notes, /尚未经过大量测试/)
  assert.match(notes, /limited testing/i)
})

test('writes once against reviewed hashes, accepts both Mac hashes, verifies a pinned manifest', async t => {
  const e = example(t)
  const digest = await e.write()
  assert.equal(digest, sha256(readFileSync(e.sums)))
  assert.equal(await e.verify(digest), digest)
  await assert.rejects(e.write(), /inventory/)
  await assert.rejects(e.verify('0'.repeat(64)), /digest/)
  await assert.rejects(checkFiles('1.0.1', '--verify', e.dir, []), /inventory/)
  assert.equal(sha256(readFileSync(e.sums)), digest)
})

test('rejects missing portable ZIP, extra file, test APK and empty file', async t => {
  const e = example(t)
  const zip = e.files.find(f => f.endsWith('-portable.zip'))
  const apk = e.files.find(f => f.endsWith('.apk'))
  renameSync(join(e.dir, zip), join(e.root, zip))
  await assert.rejects(e.write(), /inventory/)
  writeFileSync(join(e.dir, zip), zip)
  renameSync(join(e.dir, apk), join(e.dir, apk.replace('.apk', '-test.apk')))
  await assert.rejects(e.write(), /inventory/)
  writeFileSync(join(e.dir, apk), apk)
  await assert.rejects(e.write(), /inventory/)
  rmSync(join(e.dir, apk.replace('.apk', '-test.apk')))
  writeFileSync(join(e.dir, apk), '')
  await assert.rejects(e.write(), /nonempty/)
})

test('rejects symlinks', { skip: process.platform === 'win32' }, async t => {
  const e = example(t)
  const src = join(e.dir, e.files[0])
  const target = join(e.root, e.files[0])
  renameSync(src, target)
  symlinkSync(target, src)
  await assert.rejects(e.write(), /regular file/)
})

test('refuses duplicate, missing and incorrect evidence or a changed package before writing', async t => {
  const e = example(t)
  await assert.rejects(checkFiles(version, '--write', e.dir, e.refs.slice(1)), /reviewed/)
  await assert.rejects(checkFiles(version, '--write', e.dir, e.refs.concat(e.refs[0])), /reviewed/)
  appendFileSync(join(e.dir, e.files[0]), 'modified')
  await assert.rejects(e.write(), /reviewed/)
  appendFileSync(e.refs[0], 'invalid checksum')
  await assert.rejects(e.write(), /Invalid checksum/)
  assert.throws(() => readFileSync(e.sums), { code: 'ENOENT' })
})

test('rejects tampering after staging, even if the local manifest has been regenerated', async t => {
  const e = example(t)
  const digest = await e.write()
  const changed = e.files[0] + 'changed'
  writeFileSync(join(e.dir, e.files[0]), changed)
  await assert.rejects(e.verify(), /differs/)
  const text = readFileSync(e.sums, 'utf8')
  writeFileSync(e.sums, text.replace(sha256(e.files[0]), sha256(changed)))
  await assert.rejects(e.verify(digest), /digest/)
  appendFileSync(e.sums, text)
  await assert.rejects(e.verify(), /differs/)
})

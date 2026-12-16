import { execFileSync } from 'node:child_process'
import { copyFileSync, mkdtempSync, readFileSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'

// Tauri restores the raw Cargo binary after bundling. Take the exact application
// shipped in NSIS, excluding the bootstrapper, installer plugins and test data.
export function packagePortable(installer, destination) {
  const sevenZip = join(process.env.ProgramFiles, '7-Zip', '7z.exe')
  const dir = mkdtempSync(join(tmpdir(), 'sv-portable-'))
  const name = 'secret-vault.exe'
  const archive = join(dir, 'portable.zip')
  const run = args => execFileSync(sevenZip, args, { cwd: dir, windowsHide: true })
  try {
    run(['e', '-tNSIS', installer, name])
    const application = readFileSync(join(dir, name))
    if (application.subarray(0, 2).toString() !== 'MZ') throw new Error('Missing Windows application')
    run(['a', '-tzip', archive, name])
    run(['t', archive])
    copyFileSync(archive, destination)
  } finally {
    rmSync(dir, { recursive: true, force: true })
  }
}

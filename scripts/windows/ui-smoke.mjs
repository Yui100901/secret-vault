// Windows installer smoke test. Use only an isolated runner with a disposable vault.
// No tracing, screenshots, IPC shortcuts or plaintext exports.
import { execFile, spawn } from 'node:child_process'
import { createHash, createHmac } from 'node:crypto'
import { existsSync } from 'node:fs'
import { mkdtemp, readFile, rm } from 'node:fs/promises'
import { createServer } from 'node:net'
import { basename, isAbsolute, join } from 'node:path'
import { setTimeout as delay } from 'node:timers/promises'
import { fileURLToPath } from 'node:url'
import { promisify } from 'node:util'
import { chromium } from 'playwright-core'

const run = promisify(execFile)
const repo = fileURLToPath(new URL('../../', import.meta.url))
const [exe, phase, tempRoot] = process.argv.slice(2)
const phases = ['create', 'upgrade', 'portable', 'reinstall', 'transfer', 'restore']
if (process.env.SV_TEST_RUNNER !== 'github-hosted' || process.platform !== 'win32' || !phases.includes(phase) || !isAbsolute(exe ?? '') ||
    basename(exe).toLowerCase() !== 'secret-vault.exe' || !isAbsolute(tempRoot ?? '')) {
  console.error('Expected the installed Secret Vault executable, smoke phase and absolute work directory on Windows.')
  process.exit(2)
}

const csv = join(repo, 'crates/vault-core/tests/fixtures/csv/01-chromium.csv')
const backup = join(tempRoot, 'transfer.pvault')
// Synthetic, repeatable inputs. Restoring under a different master proves re-encryption.
const master = phase === 'restore' ? 'Fixture-restore-2' : 'Fixture-original-1'
const backupPassword = 'Fixture-transfer-3'
const seed = 'GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ' // RFC 6238 Appendix B, SHA-1
const secrets = [
  ['密码', 'sample-login-password'],
  ['测试密钥', 'sample-key-value'],
  ['TOTP 原始密钥', seed],
  ['备用码 · 2 个', 'sample-01\nsample-02'],
  ['敏感备注', 'sample-private-note'],
]
const accounts = ['Alpha', 'Bravo', 'Charlie']
const manual = ['Bravo', 'Alpha', 'Charlie']
const favorites = ['Charlie', 'Alpha']
const imported = ['示例邮箱', '示例代码库', '独立应用']
let stage = 'start installed application'

function check(ok) {
  if (!ok) throw new Error('Unexpected test result')
}

async function freePort() {
  const server = createServer()
  return new Promise((resolve, reject) => {
    server.on('error', reject)
    server.listen(0, '127.0.0.1', () => {
      const { port } = server.address()
      server.close(() => resolve(port))
    })
  })
}

async function attach(child, port) {
  const url = 'http://127.0.0.1:' + port
  const deadline = Date.now() + 45000
  let browser
  stage = 'wait for local WebView2 endpoint'
  while (Date.now() < deadline && child.exitCode === null && child.signalCode === null) {
    if (!browser?.isConnected()) {
      try {
        const endpoint = await fetch(url + '/json/version', { signal: AbortSignal.timeout(2000) })
        if (!endpoint.ok) throw new Error('WebView2 is not ready')
        stage = 'attach Playwright to WebView2'
        browser = await chromium.connectOverCDP(url, { timeout: 10000 })
      } catch {
        await delay(300)
        continue
      }
    }
    stage = 'find local Secret Vault webview'
    const pages = browser.contexts().flatMap(context => context.pages())
      .filter(page => ['http://tauri.localhost', 'https://tauri.localhost'].includes(new URL(page.url()).origin))
    if (pages.length === 1 && await pages[0].title() === 'Secret Vault') {
      stage = 'wait for Secret Vault welcome screen'
      const page = pages[0]
      page.setDefaultTimeout(20000)
      await page.bringToFront()
      await page.locator('#root .brand strong').filter({ hasText: /^Secret Vault$/ }).waitFor()
      return { browser, page }
    }
    await delay(250)
  }
  await browser?.close()
  throw new Error('WebView2 did not become ready')
}

async function closeInstalledApp(child, exited) {
  if (!child.pid) return
  if (child.exitCode === null && child.signalCode === null) {
    // WM_CLOSE runs Tauri's normal CloseRequested/Destroyed handlers.
    await run('pwsh.exe', ['-NoProfile', '-NonInteractive', '-Command',
      '[void]([System.Diagnostics.Process]::GetProcessById(' + child.pid + ').CloseMainWindow())',
    ], { windowsHide: true, timeout: 10000 }).catch(() => {})
    await Promise.race([exited, delay(12000, null, { ref: false })])
  }
  if (child.exitCode === null && child.signalCode === null) {
    // Only terminate our own child if graceful exit failed. Never pass this test.
    child.kill()
    await exited
    throw new Error('Forced termination')
  }
  check(child.exitCode === 0)
}

function expectedTotp(step) {
  const input = Buffer.alloc(8)
  input.writeBigUInt64BE(BigInt(step))
  const mac = createHmac('sha1', '12345678901234567890').update(input).digest()
  const code = (mac.readUInt32BE(mac.at(-1) & 15) & 0x7fffffff) % 1000000
  return String(code).padStart(6, '0')
}

// Only after this app confirms a successful test copy. No clipboard text is sent
// to the parent or the console. Windows may have converted LF to CRLF.
async function verifyCopy(expected) {
  const { stdout } = await run('pwsh.exe', ['-NoProfile', '-NonInteractive', '-STA', '-Command',
    '$ErrorActionPreference = "Stop"; ' +
    '$text = (Get-Clipboard -Raw).Replace([string][char]13, [string]::Empty); ' +
    '[Convert]::ToHexString([System.Security.Cryptography.SHA256]::HashData([Text.Encoding]::UTF8.GetBytes($text)))',
  ], { timeout: 10000, windowsHide: true })
  check(expected.some(text => createHash('sha256').update(text).digest('hex') === stdout.trim().toLowerCase()))
}

async function exercise(page, child) {
  const button = name => page.getByRole('button', { name, exact: true })
  const click = name => button(name).click()
  const fill = (name, value) => page.locator('[name="' + name + '"]').fill(value)
  const modal = page.locator('dialog[open]')
  const list = page.locator('.select-entry strong')
  const mode = page.locator('.sort select')

  async function expectOrder(names) {
    await page.waitForFunction(expected => {
      const rows = [...document.querySelectorAll('.select-entry strong')]
      return rows.length === expected.length && rows.every((n, i) => n.textContent === expected[i])
    }, names)
  }

  async function addAccount(name) {
    await click('新增')
    await fill('name', name)
    await fill('username', name.toLowerCase() + '-demo')
    await fill('urls', 'https://' + name.toLowerCase() + '.example.test')
    await fill('password', secrets[0][1])
    if (name === 'Alpha') {
      await click('添加普通密钥')
      await fill('keyLabel0', secrets[1][0])
      await fill('keyValue0', secrets[1][1])
      await fill('totp', seed)
      await fill('backupCodes', secrets[3][1])
      await fill('sensitiveNote', secrets[4][1])
    }
    await click('保存账号')
    await modal.waitFor({ state: 'detached' })
    await list.filter({ hasText: name }).waitFor()
  }

  async function checkLists(all) {
    stage = 'verify all records and independent favorite order'
    await expectOrder(all)
    check(await mode.inputValue() === 'manual')
    await page.getByRole('navigation').getByRole('button', { name: /^收藏/ }).click()
    await expectOrder(favorites)
    check(await mode.inputValue() === 'manual')
    await page.getByRole('navigation').getByRole('button', { name: /^全部/ }).click()
    await expectOrder(all)
  }

  async function checkSecrets() {
    stage = 'verify live TOTP without reauthentication'
    await page.locator('.select-entry').filter({ hasText: 'Alpha' }).click()
    // Capture time and text together so a refresh cannot replace the code between reads.
    const sample = await page.waitForFunction(() => {
      const text = document.querySelector('.otp-line strong')?.textContent
      return /^\d{3}\s\d{3}$/.test(text) && { shown: text.replace(/\s/g, ''), now: Date.now() }
    })
    const { shown, now } = await sample.jsonValue()
    check([now, now - 1000].some(t => expectedTotp(Math.floor(t / 30000)) === shown))
    check(await modal.count() === 0)
    if (phase === 'create') {
      stage = 'copy current TOTP without reauthentication'
      await click('复制当前动态验证码')
      await page.getByRole('status').filter({ hasText: '已复制当前动态验证码' }).waitFor()
      check(await modal.count() === 0)
      const copiedAt = Math.floor(Date.now() / 30000)
      await verifyCopy([expectedTotp(copiedAt), expectedTotp(copiedAt - 1)])
    }
    const revealed = page.locator('.revealed')
    for (const [label, expected] of secrets) {
      for (const action of phase === 'create' ? ['查看', '复制'] : ['查看']) {
        stage = 'reject incorrect master for ' + action + label
        check(await revealed.count() === 0)
        if (action === '复制') {
          await click('复制用户名')
          await page.getByRole('status').filter({ hasText: '已复制用户名' }).waitFor()
        }
        await click(action + label)
        await modal.waitFor()
        await fill('master', 'Fixture-invalid-only')
        await click('验证并' + action)
        await modal.getByRole('alert').filter({ hasText: '密码不正确' }).waitFor()
        check(await revealed.count() === 0)
        if (action === '复制') await verifyCopy(['alpha-demo'])
        stage = 'verify authorized ' + action + label
        await fill('master', master)
        await click('验证并' + action)
        if (action === '复制') {
          await page.getByRole('status').filter({ hasText: '已复制' + label }).waitFor()
          check(await revealed.count() === 0)
          await verifyCopy([expected])
        } else {
          await revealed.first().waitFor()
          check((await revealed.allTextContents()).join('\n') === expected)
          if (phase === 'create') {
            await click('复制' + label)
            await verifyCopy([expected])
            check(await modal.count() === 0)
            check(await revealed.count() > 0)
          }
          await click('隐藏' + label)
          await revealed.first().waitFor({ state: 'detached' })
        }
      }
    }
    if (phase === 'create') {
      stage = 'account-scoped disclosure and individual recovery code'
      await click('显示全部')
      await fill('master', master)
      await click('验证并查看')
      await button('立即隐藏').waitFor()
      await click('复制第 2 条备用码')
      await verifyCopy(['sample-02'])
      check(await modal.count() === 0)
      await click('立即隐藏')
      check(await revealed.count() === 0)
    }
  }

  async function selectFile(trigger, file) {
    await click(trigger)
    const operation = stage
    stage = operation + ' / choose file'
    try {
      await run('pwsh.exe', ['-NoProfile', '-NonInteractive', '-File', 'scripts/windows/select-file.ps1',
        '-ProcessId', String(child.pid), '-FilePath', file,
      ], { cwd: repo, windowsHide: true, timeout: 45000 })
    } catch (error) {
      const state = error.stdout?.match(/^PICKER ([a-z 0-9-]+)$/m)?.[1] ?? 'helper failed'
      stage = operation + ' / ' + state
      throw error
    }
    stage = operation + ' / complete operation'
    if (file === csv) {
      await page.bringToFront()
      await modal.getByText(/预计新增 3 条，跳过 3 条/).waitFor()
      await click('确认导入')
    }
    await modal.waitFor({ state: 'detached', timeout: 45000 })
    await page.bringToFront()
    await page.getByRole('heading', { name: '我的账号' }).waitFor()
    stage = operation
  }

  const create = phase === 'create' || phase === 'restore'
  stage = create ? 'create empty vault' : 'unlock existing vault'
  await page.getByRole('heading', { name: create ? '创建个人密码本' : '解锁密码本' }).waitFor()
  await fill('master', master)
  if (create) await fill('confirm', master)
  await click(create ? '创建并进入' : '解锁')
  await page.getByRole('heading', { name: '我的账号' }).waitFor()

  if (phase === 'create') {
    stage = 'add three synthetic accounts'
    for (const name of accounts) await addAccount(name)
    stage = 'save independent list and favorite ordering'
    await click('收藏 Alpha')
    await button('取消收藏 Alpha').waitFor()
    await click('收藏 Charlie')
    await button('取消收藏 Charlie').waitFor()
    await click('上移 Bravo')
    await expectOrder(manual)
    await mode.selectOption('nameAsc')
    await expectOrder(accounts)
    await mode.selectOption('manual')
    await expectOrder(manual)
    await page.getByRole('navigation').getByRole('button', { name: /^收藏/ }).click()
    await click('上移 Charlie')
    await expectOrder(favorites)
    await page.getByRole('navigation').getByRole('button', { name: /^全部/ }).click()
  }

  if (phase !== 'restore') await checkLists(manual)
  if (phase === 'transfer' || phase === 'restore') {
    const restore = phase === 'restore'
    stage = restore ? 'restore encrypted file through native picker' : 'import browser CSV through native picker'
    await click('导入账号')
    if (restore) await fill('filePassword', backupPassword)
    await selectFile('选择文件并导入', restore ? backup : csv)
    await checkLists([...manual, ...imported])
    stage = 'check leading zeros in imported password'
    await list.filter({ hasText: '独立应用' }).click()
    await click('查看密码')
    await fill('master', master)
    await click('验证并查看')
    await page.locator('.revealed').waitFor()
    check(await page.locator('.revealed').textContent() === '000042')
    await click('隐藏密码')
    if (!restore) {
      stage = 'export encrypted vault through native picker'
      check(!existsSync(backup))
      await click('导出全部账号')
      await fill('filePassword', backupPassword)
      await fill('repeat', backupPassword)
      await fill('master', master)
      // Enter the basename as a user would and let the selected format append .pvault.
      await selectFile('验证并导出', backup.slice(0, -'.pvault'.length))
      stage = 'verify encrypted backup on disk'
      let bytes
      for (let attempt = 0; attempt < 10; attempt++) {
        try {
          bytes = await readFile(backup)
          break
        } catch (error) {
          if (attempt === 9 || !['EBUSY', 'EACCES', 'ENOENT'].includes(error.code)) {
            stage += ' / ' + (error.code ?? 'read failed')
            throw error
          }
          await delay(250)
        }
      }
      check(bytes.length > 77 && bytes.subarray(0, 8).toString() === 'PVLTFILE')
      for (const [, value] of secrets) check(!bytes.includes(value))
    }
  }
  await checkSecrets()
  if (phase === 'restore') {
    stage = 'create a TOTP-only account from an otpauth URI in WebView2'
    await click('添加动态码 (TOTP / 2FA / MFA)')
    await fill('totp', 'otpauth://totp/Example%3Aalice?secret=' + seed)
    await modal.locator('[role=status]').filter({ hasText: 'alice' }).waitFor()
    check((await modal.locator('[name=name]').inputValue()).includes('alice'))
    await fill('name', 'Quick OTP')
    await click('保存账号')
    await modal.waitFor({ state: 'detached' })
    await page.locator('.account h1').filter({ hasText: 'Quick OTP' }).waitFor()
    check(await list.count() === manual.length + imported.length + 1)
    check(await button('查看密码').count() === 0)
    await click('复制当前动态验证码')
    await page.getByRole('status').filter({ hasText: '已复制当前动态验证码' }).waitFor()
    const copiedAt = Math.floor(Date.now() / 30000)
    await verifyCopy([expectedTotp(copiedAt), expectedTotp(copiedAt - 1)])
    stage = 'keep raw seed behind independent master verification'
    await click('查看TOTP 原始密钥')
    await modal.locator('[name=master]').waitFor()
    check(await page.locator('.revealed').count() === 0)
    await click('取消')
    await modal.waitFor({ state: 'detached' })
    console.log('PASS installed URI, renamed TOTP-only account, verified clipboard and seed reauthentication')
  }
  stage = 'lock before closing'
  await click('锁定密码本')
  await page.getByRole('heading', { name: '解锁密码本' }).waitFor()
}

async function main() {
  const profile = await mkdtemp(join(tempRoot, 'webview-'))
  let browser, child, exited
  try {
    const port = await freePort()
    // Node and pwsh retain the runner PATH. Only the installed app gets a clean PATH.
    const env = { ...process.env }
    for (const key of Object.keys(env)) if (key.toUpperCase() === 'PATH') delete env[key]
    const windows = process.env.SystemRoot || 'C:\\Windows'
    child = spawn(exe, [], {
      stdio: 'ignore',
      env: {
        ...env,
        PATH: join(windows, 'System32') + ';' + windows,
        WEBVIEW2_USER_DATA_FOLDER: profile,
        WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS:
          '--remote-debugging-address=127.0.0.1 --remote-debugging-port=' + port + ' --disable-background-networking',
      },
    })
    exited = new Promise(resolve => { child.once('error', resolve); child.once('exit', resolve) })
    check(child.pid)
    stage = 'connect to isolated WebView2'
    const target = await attach(child, port)
    browser = target.browser
    // Simulate offline use in this WebView2 only. The runner stays connected
    // and the native vault still handles the same unlock and disclosure checks.
    if (phase === 'reinstall') {
      stage = 'put the reinstalled app WebView2 offline'
      await target.page.context().setOffline(true)
      await target.page.waitForFunction(() => navigator.onLine === false)
    }
    await exercise(target.page, child)
    if (phase === 'reinstall') {
      stage = 'verify WebView2 stayed offline through lock'
      check(await target.page.evaluate(() => navigator.onLine === false))
      console.log('PASS reinstalled app with WebView2 offline: unlock, records, TOTP, disclosure and lock')
    }
    stage = 'close installed app and remove temporary WebView2 profile'
  } finally {
    try {
      if (child) await closeInstalledApp(child, exited)
    } finally {
      await browser?.close().catch(() => {})
      await rm(profile, { recursive: true, force: true, maxRetries: 12, retryDelay: 180 })
    }
  }
}

// Playwright errors can include fill values and DOM text. Report only the known step.
try {
  await main()
  console.log('PASS Windows installed application: ' + phase)
} catch (error) {
  const safeTypes = ['Error', 'TypeError', 'TimeoutError', 'RangeError', 'AbortError']
  const type = safeTypes.includes(error?.name) ? error.name : 'Failure'
  const line = error?.stack?.match(/ui-smoke\.mjs:(\d+):\d+/)?.[1] ?? '?'
  console.error('FAIL Windows installed application: ' + phase + ' / ' + stage + ' / ' + type + ' at line ' + line)
  process.exitCode = 1
}

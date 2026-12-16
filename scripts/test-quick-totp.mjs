import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'

// Feed the same public RFC fixture as qr.rs into a synthetic video stream.
// No application account, test camera hardware, or external site is required.
export async function testQuickTotp(page) {
  const qr = (await readFile('src-tauri/src/qr-test.txt', 'utf8')).trim().split(/\r?\n/)
  const button = name => page.getByRole('button', { name, exact: true })
  const quick = page.locator('.quick-totp-button')
  const dialog = page.locator('dialog')
  const name = dialog.locator('[name=name]')
  const secret = dialog.locator('[name=totp]')
  const preview = dialog.locator('.totp-editor [role=status]')
  const scan = dialog.locator('.camera-trigger')
  const save = dialog.locator('button[type=submit]')
  const alert = dialog.getByRole('alert')
  const read = key => page.evaluate(key => window.vaultTest[key], key)
  const mode = value => page.evaluate(value => { window.vaultTest.mode = value }, value)
  const fit = async () => {
    assert(await dialog.evaluate(el => el.scrollWidth <= el.clientWidth))
    assert(await page.locator('.list-head').evaluate(el => el.scrollWidth <= el.clientWidth))
  }
  await page.evaluate(() => localStorage.removeItem('secret-vault.locale'))
  await page.setViewportSize({ width: 320, height: 680 })
  await page.goto('http://tauri.localhost/')
  await page.locator('[name=master]').waitFor()
  await page.evaluate(qr => {
    const f = window.vaultTest
    Object.assign(f, { prepares: 0, opens: 0, frames: 0, saves: [], nativeScans: 0 })
    const timeout = window.setTimeout
    window.setTimeout = (handler, ms, ...args) =>
      timeout(handler, f.mode === 'timeout' && ms === 60_000 ? 150 : ms, ...args)
    const bridge = window.__TAURI_INTERNALS__
    const invoke = bridge.invoke
    let state
    const metadata = { issuer: 'Example', account: 'alice', algorithm: 'SHA1', digits: 6, period: 30 }
    bridge.invoke = async (cmd, args) => {
      const r = args.request
      if (r?.op === 'unlock') {
        state = await invoke(cmd, args)
        state.entries = []
        state.layout.allIds = []
        return structuredClone(state)
      }
      if (r?.op === 'save') {
        if (f.mode === 'expired') throw 'EXPIRED'
        f.saves.push(r)
        const id = 'new' + f.saves.length
        state.entries.push({
          id, name: r.draft.name, username: '', email: '', phone: '', aliases: [], urls: [], note: '',
          hasPassword: false, hasSensitiveNote: false, hasTotp: true, fields: [], sensitiveFields: [],
          keyLabels: [], backupCount: 0, loginLinks: [], updatedAt: new Date().toISOString(),
        })
        state.layout.allIds.push(id)
        return structuredClone(state)
      }
      if (r?.op === 'copyTotp') { f.copiedCode = r.id; return }
      if (r?.op === 'prepareCamera') {
        f.prepares++
        if (f.mode === 'gate') await new Promise(resolve => { f.openGate = resolve })
        return
      }
      if (r?.op === 'scanCamera') {
        f.nativeScans++
        if (f.mode === 'denied') throw 'UNSUPPORTED'
        return { ...metadata, issuer: '', account: '', token: 'android' }
      }
      if (r?.op === 'scanFrame') {
        f.frames++
        const plane = atob(r.luma)
        f.valid = r.width === 720 && r.height === 720 && r.version === state.version &&
          plane.length === 720 * 720 && plane.charCodeAt(0) > 200 && plane.charCodeAt(79 * 720 + 79) < 50
        if (f.mode === 'invalid') throw 'INVALID'
        if (f.mode === 'delay') {
          await new Promise(resolve => { f.finishFrame = resolve })
          return { ...metadata, token: 'frame-late' }
        }
        if (f.mode === 'empty' || f.mode === 'timeout' || f.frames === 1) return null
        return { ...metadata, token: 'desktop' }
      }
      return invoke(cmd, args)
    }
    Object.defineProperty(navigator, 'mediaDevices', { configurable: true, value: {
      async getUserMedia(constraints) {
        f.opens++
        if (constraints.audio !== false) throw new Error('Unexpected audio request')
        if (f.mode === 'denied') throw new DOMException('Denied', 'NotAllowedError')
        if (f.mode === 'pending') await new Promise(resolve => { f.grant = resolve })
        const bitmap = document.createElement('canvas')
        bitmap.width = bitmap.height = qr.length * 20
        const ctx = bitmap.getContext('2d')
        const stream = bitmap.captureStream(10)
        f.track = stream.getVideoTracks()[0]
        qr.forEach((row, y) => [...row].forEach((value, x) => {
          ctx.fillStyle = value === '1' ? 'black' : 'white'
          ctx.fillRect(x * 20, y * 20, 20, 20)
        }))
        return stream
      },
    } })
  }, qr)
  await page.locator('[name=master]').fill('fixture-only')
  await button('解锁').click()
  await button('添加动态码 (TOTP / 2FA / MFA)').click()
  await fit()
  assert.equal(await read('prepares'), 0)
  assert.equal(await read('opens'), 0)
  assert.equal(await name.inputValue(), '')
  assert(await save.isDisabled())
  await secret.fill('invalid')
  await alert.filter({ hasText: 'Base32' }).waitFor()
  assert(await save.isDisabled())
  await secret.fill('JBSWY3DPEHPK3PXP')
  await preview.filter({ hasText: 'SHA1 · 6 位 · 30 秒' }).waitFor()
  await name.fill('  ')
  assert(await save.isDisabled())
  await name.fill(' Work ')
  await save.evaluate(el => { el.click(); el.click() })
  await button('复制当前动态验证码').click()
  assert.equal(await read('copiedCode'), 'new1')
  assert.equal(await page.locator('.otp-line strong').innerText(), '001 236')
  assert.match(await page.locator('.otp-line span').innerText(), /^\d+ 秒$/)
  assert.equal((await read('saves')).length, 1)
  const [first] = await read('saves')
  assert.equal(first.draft.name, 'Work')
  assert.equal(first.draft.totp, 'JBSWY3DPEHPK3PXP')
  assert.deepEqual([first.draft.password, first.draft.username, first.draft.urls], ['', '', []])
  await button('返回列表').click()
  await quick.click()
  await secret.fill('otpauth://totp/Example%3Aalice?secret=JBSWY3DPEHPK3PXP&algorithm=SHA256&digits=8&period=60')
  await preview.filter({ hasText: 'SHA256 · 8 位 · 60 秒' }).waitFor()
  assert.equal(await name.inputValue(), 'Example · alice')
  await name.fill('Work')
  await save.click()
  await button('返回列表').click()
  assert.equal(await page.locator('.select-entry strong').count(), 2)
  assert.equal((await read('saves'))[1].id, undefined)
  await quick.click()
  await button('从图片导入二维码').click()
  await button('放弃本次识别').waitFor()
  await fit()
  assert.equal(await secret.inputValue(), '')
  await mode('expired')
  await save.click()
  await alert.filter({ hasText: '过期' }).waitFor()
  assert(await save.isDisabled())
  await button('放弃本次识别').click()
  await alert.waitFor({ state: 'hidden' })
  await button('取消').click()
  assert.equal((await read('saves')).length, 2)
  console.log('PASS TOTP-only account from empty vault, manual and URI, duplicate click, same name, expired image review')

  await quick.click()
  await mode('gate')
  await button('扫描二维码').click()
  await page.waitForFunction(() => !!window.vaultTest.openGate)
  await button('停止扫描').click()
  await page.evaluate(() => window.vaultTest.openGate())
  assert.equal(await read('opens'), 0)
  await secret.fill('JBSWY3DPEHPK3PXP')
  await preview.waitFor()
  await mode('denied')
  await scan.click()
  await alert.filter({ hasText: '相机' }).waitFor()
  assert(await secret.isEnabled())
  assert.equal(await secret.inputValue(), 'JBSWY3DPEHPK3PXP')
  await mode('ok')
  await scan.click()
  await button('放弃本次识别').waitFor()
  await page.waitForFunction(() => document.activeElement?.name === 'name')
  assert(await read('valid'))
  assert.equal(await read('frames'), 2)
  assert.equal(await read('prepares'), 3)
  assert.equal(await secret.inputValue(), '')
  assert.equal(await page.evaluate(() => window.vaultTest.track.readyState), 'ended')
  assert.equal(await name.inputValue(), 'Example · alice')
  assert.equal((await read('saves')).length, 2)
  await name.fill('My OTP')
  await save.click()
  await button('复制当前动态验证码').click()
  const third = (await read('saves'))[2]
  assert.deepEqual([third.draft.name, third.draft.totp, third.totpToken], ['My OTP', '', 'desktop'])
  assert.equal(await read('copiedCode'), 'new3')
  console.log('PASS desktop video, single in-flight grayscale frames, stop on match, rename, explicit save and copy')

  await page.setViewportSize({ width: 1080, height: 720 })
  await button('Switch to English').click()
  await button('Add a one-time code (TOTP / 2FA / MFA)').click()
  await mode('timeout')
  await scan.click()
  await alert.filter({ hasText: 'timed out' }).waitFor()
  assert.equal(await page.evaluate(() => window.vaultTest.track.readyState), 'ended')
  await mode('invalid')
  await scan.click()
  await alert.filter({ hasText: 'one valid TOTP' }).waitFor()
  await mode('pending')
  await scan.click()
  await page.waitForFunction(() => !!window.vaultTest.grant)
  await button('Stop scanning').click()
  await page.evaluate(() => window.vaultTest.grant())
  await page.waitForFunction(() => window.vaultTest.track.readyState === 'ended')
  await mode('delay')
  await scan.click()
  await page.waitForFunction(() => !!window.vaultTest.finishFrame)
  await button('Stop scanning').click()
  await page.evaluate(() => window.vaultTest.finishFrame())
  await page.waitForFunction(() => window.vaultTest.dismissed === 'frame-late')
  assert(await save.isDisabled())
  await button('Cancel').click()

  await page.evaluate(() => Object.defineProperty(navigator, 'userAgent', {value:'Android', configurable:true}))
  await page.setViewportSize({ width: 320, height: 620 })
  await button('Back to list').click()
  await quick.click()
  await fit()
  await mode('denied')
  await button('Scan QR code').click()
  await alert.filter({ hasText: 'Camera unavailable' }).waitFor()
  await mode('ok')
  await button('Scan QR code').click()
  await button('Discard scanned code').waitFor()
  await fit()
  await page.waitForFunction(() => document.activeElement?.name === 'name')
  assert.equal(await name.inputValue(), '')
  assert(await save.isDisabled())
  await name.fill('Phone')
  await save.click()
  await button('Copy current one-time code').click()
  assert.equal((await read('saves'))[3].totpToken, 'android')
  assert.equal(await read('nativeScans'), 2)
  assert.equal(await read('copiedCode'), 'new4')
  assert.match(await page.locator('.otp-line span').innerText(), /^\d+s$/)
  await page.evaluate(() => { delete navigator.userAgent })
  await button('Back to list').click()
  await quick.click()
  await mode('empty')
  await scan.click()
  await page.waitForFunction(() => window.vaultTest.track.readyState === 'live')
  await page.evaluate(() => window.vaultTest.handlers['vault-locked']())
  await page.waitForFunction(() => window.vaultTest.track.readyState === 'ended')
  await page.getByRole('heading', {name:'Unlock your vault'}).waitFor()
  assert.equal((await read('saves')).length, 4)
  assert.deepEqual(await page.evaluate(() => ({...localStorage})), {'secret-vault.locale':'en'})
  console.log('PASS camera denial, ambiguity, timeout, cancel, delayed permissions, late frames, Android IPC, nameless QR and lock cleanup')
}

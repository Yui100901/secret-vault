// Synthetic IPC responses and controllable clocks. Native tests cover actual
// decryption, allowed fields, denied writes and the clipboard cleanup timer.
import assert from 'node:assert/strict'

export async function testAuthorization(page) {
  const button = name => page.getByRole('button', { name, exact: true })
  const master = page.locator('[name=master]')
  const values = page.locator('[data-secret-output]')
  const periodStart = Date.UTC(2026, 0, 1, 0, 1)
  const verify = async (name = '查看密码') => {
    await button(name).click()
    await master.fill('fixture-only')
    await button('验证并查看').click()
  }
  const hidden = async () => {
    await values.first().waitFor({ state: 'detached' })
    assert.equal(await values.count(), 0)
  }
  await page.setViewportSize({ width: 1080, height: 760 })
  await page.clock.install({ time: new Date(periodStart - 60000) })
  const markers = ['fixture-only', 'key-only', 'seed-only', 'fixture-note', 'test-file-password']
  let logged = false
  const observe = msg => { if (markers.some(value => msg.text().includes(value))) logged = true }
  page.on('console', observe)
  await page.goto('http://tauri.localhost/')
  await button('解锁').waitFor()
  await page.clock.pauseAt(new Date(periodStart))
  await page.evaluate(() => {
    const ipc = window.__TAURI_INTERNALS__
    const invoke = ipc.invoke
    const fixture = window.vaultTest
    ipc.invoke = async (command, args) => {
      const r = args?.request
      if (r?.op === 'importFile') throw 'FILE_BUSY'
      if (fixture.holdSuccess && ['copy', 'copyTotp'].includes(r?.op)) {
        await new Promise(res => { fixture.finishSuccess = res })
        return
      }
      if (r?.op === 'totp') {
        const period = Math.floor(Date.now() / 30000)
        const result = { code: period % 2 ? '000222' : '000111', expiresAt: (period + 1) * 30 }
        if (fixture.delayCode) await new Promise(res => { fixture.finishCode = res })
        return result
      }
      if (r?.op === 'copyTotp') {
        if (fixture.delayLocked) {
          return new Promise((_, reject) => { fixture.rejectCopy = () => reject('LOCKED') })
        }
        fixture.copyTotp = r
        return
      }
      if (r?.op === 'copy' && r.master === 'bad') throw 'AUTH'
      if (r?.op === 'copy' && fixture.delayCopy) {
        await new Promise(res => { fixture.finishCopy = res })
        return
      }
      return invoke(command, args)
    }
  })
  await master.fill('fixture-only')
  await button('解锁').click()
  await page.locator('.otp-line strong').getByText('000 111').waitFor()
  await page.locator('.security-help summary').click()
  await page.getByText(/普通备注在解锁后即可阅读/).waitFor()
  await button('复制密码').click()
  await master.fill('bad')
  await button('验证并复制').click()
  await page.getByRole('alert').waitFor()
  assert.equal(await page.evaluate(() => window.vaultTest.copied), undefined)
  await master.fill('fixture-only')
  await button('验证并复制').click()
  await page.locator('dialog').waitFor({ state: 'detached' })
  assert.deepEqual(await page.evaluate(() => window.vaultTest.copied), ['0', 'password'])
  await hidden()
  await button('复制密码').click()
  await button('验证并复制').waitFor()
  await button('取消').click()
  await verify()
  await values.first().waitFor()
  for (const elapsed of [0, 1000, 13000]) {
    if (elapsed) await page.clock.fastForward(elapsed)
    await button('复制密码').click()
    assert.deepEqual(await page.evaluate(() => window.vaultTest.copied), ['0', 'password', 'view-password'])
    assert.equal(await page.locator('dialog').count(), 0)
  }
  await page.clock.fastForward(1000)
  await hidden()
  await button('复制密码').click()
  await button('取消').click()
  console.log('PASS one-shot copy, failed verification and the 0/1/14/15 second grant boundary')

  await verify('显示全部')
  await button('立即隐藏').waitFor()
  await page.clock.fastForward(15000)
  await page.getByText('000 222', { exact: true }).waitFor()
  await button('复制当前动态验证码').click()
  assert.deepEqual(await page.evaluate(() => window.vaultTest.copyTotp), { op: 'copyTotp', id: '0' })
  await button('Switch to English').click()
  await page.getByText(/Regular notes are visible/).waitFor()
  await page.clock.fastForward(104000)
  await button('Copy backup code 1').click()
  assert.deepEqual(await page.evaluate(() => window.vaultTest.copied), ['0', 'backup:0', 'view-all'])
  await button('切换到简体中文').click()
  await page.clock.fastForward(1000)
  await hidden()
  await verify()
  await values.first().waitFor()
  await page.clock.setSystemTime(new Date(periodStart))
  await page.clock.fastForward(1000)
  await page.getByText('000 111', { exact: true }).waitFor()
  await page.clock.fastForward(14000)
  await hidden()
  await page.evaluate(() => { window.vaultTest.delayCode = true })
  await page.clock.fastForward(15000)
  await page.waitForFunction(() => !!window.vaultTest.finishCode)
  await page.clock.fastForward(30000)
  await page.evaluate(() => {
    window.vaultTest.delayCode = false
    window.vaultTest.finishCode()
  })
  await page.clock.fastForward(100)
  await page.getByText('000 111', { exact: true }).waitFor()
  console.log('PASS 119/120 second boundary, language switch, TOTP rollover, late response and clock rollback')

  await page.evaluate(() => { window.vaultTest.delayCopy = true })
  await button('复制密码').click()
  await master.fill('fixture-only')
  await button('验证并复制').click()
  await page.waitForFunction(() => !!window.vaultTest.finishCopy)
  await page.evaluate(() => window.vaultTest.handlers['vault-back']())
  await page.locator('dialog').waitFor({ state: 'detached' })
  await page.evaluate(() => window.vaultTest.finishCopy())
  assert.equal(await page.locator('.toast').count(), 0)
  await page.evaluate(() => { window.vaultTest.delayView = true })
  await verify('显示全部')
  await page.waitForFunction(() => !!window.vaultTest.finishView)
  await button('取消').click()
  await page.evaluate(() => { window.vaultTest.delayView = false })
  await verify()
  await values.first().waitFor()
  await page.evaluate(() => window.vaultTest.finishView())
  assert.deepEqual(await values.evaluateAll(nodes => nodes.map(n => n.dataset.secretOutput)), ['password'])
  await page.clock.fastForward(299000)
  await button('查看密码').waitFor()
  await page.clock.fastForward(1000)
  await button('解锁').waitFor()
  await page.clock.resume()
  console.log('PASS cancelled copy, superseded reveal and 5 minute idle lock despite TOTP refreshes')

  // An IPC call from a prior session may finish after a fresh unlock.
  const unlock = async () => {
    await master.fill('fixture-only')
    await button('解锁').click()
    await button('复制当前动态验证码').waitFor()
  }
  const queueCopy = async () => {
    await page.evaluate(() => {
      window.vaultTest.delayLocked = true
      delete window.vaultTest.rejectCopy
    })
    await button('复制当前动态验证码').click()
    await page.waitForFunction(() => !!window.vaultTest.rejectCopy)
  }
  await unlock()
  for (const [name, leave] of [
    ['复制用户名', () => page.evaluate(() => window.dispatchEvent(new Event('blur')))],
    ['复制当前动态验证码', () => page.locator('.select-entry').nth(1).click()],
  ]) {
    await page.evaluate(() => { window.vaultTest.holdSuccess = true })
    await button(name).click()
    await page.waitForFunction(() => !!window.vaultTest.finishSuccess)
    await leave()
    await page.evaluate(async () => {
      const f = window.vaultTest
      f.holdSuccess = false
      f.finishSuccess()
      delete f.finishSuccess
      window.dispatchEvent(new Event('focus'))
      await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)))
    })
    assert.equal(await page.locator('.toast').count(), 0, 'Stale success must not confirm a copy')
  }
  console.log('PASS delayed username and TOTP copy replies after blur and account switch')

  for (const [open, submit, busy, cancel, toggle] of [
    ['导入账号', '选择文件并导入', /另一个文件操作/, '取消', 'Switch to English'],
    ['Import accounts', 'Choose file and import', /Another file operation/, 'Cancel', '切换到简体中文'],
  ]) {
    await button(open).click()
    const filePassword = page.locator('[name=filePassword]')
    await filePassword.fill('test-file-password')
    await button(submit).click()
    assert.match(await page.getByRole('alert').innerText(), busy)
    assert.equal(await filePassword.inputValue(), '')
    await button(cancel).click()
    await button(toggle).click()
  }
  await queueCopy()
  await page.evaluate(() => window.vaultTest.handlers['vault-locked']())
  await button('解锁').waitFor()
  await unlock()
  const staleEvents = await page.evaluate(async () => {
    let events = 0
    const onLock = () => { events++ }
    window.addEventListener('vault-locked', onLock)
    window.vaultTest.rejectCopy()
    await new Promise(resolve => setTimeout(resolve, 0))
    window.removeEventListener('vault-locked', onLock)
    return events
  })
  assert.equal(staleEvents, 0, 'A stale rejection must not lock the new session')
  await queueCopy()
  await page.evaluate(() => window.vaultTest.rejectCopy())
  await button('解锁').waitFor()
  console.log('PASS only a current session LOCKED reply locks the vault')

  // Inspect only this isolated browser context. Never print any captured data.
  const clean = await page.evaluate(async markers => {
    const rendered = document.body.textContent + Array.from(document.querySelectorAll('input, textarea'), n => n.value).join('')
    return !markers.some(value => rendered.includes(value))
      && Object.keys(localStorage).every(key => key === 'secret-vault.locale')
      && localStorage.getItem('secret-vault.locale') === 'zh-CN'
      && sessionStorage.length === 0 && document.cookie === ''
      && (await indexedDB.databases()).length === 0
      && (!window.caches || (await caches.keys()).length === 0)
  }, markers)
  page.off('console', observe)
  assert(clean && !logged, 'Unexpected browser persistence, rendered secret or console marker')
  console.log('PASS bilingual busy picker, cleared file password and browser storage after lock')
}

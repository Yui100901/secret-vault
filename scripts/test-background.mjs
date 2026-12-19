// Synthetic window/visibility events. The native clock and SQLite preferences
// are exercised separately so that no test needs an actual password or sleep.
import assert from 'node:assert/strict'

export async function testBackground(page) {
  const button = name => page.getByRole('button', { name, exact:true })
  const master = page.locator('[name=master]')
  const values = page.locator('[data-secret-output]')
  const advance = ms => page.clock.fastForward(ms)
  const unlock = async () => {
    await master.fill('fixture-only')
    await button('解锁').click()
    await page.locator('.sidebar').waitFor()
  }
  const locked = async () => {
    await button('解锁').waitFor()
    assert.equal(await page.evaluate(() => window.vaultTest.status), 'locked')
    assert.equal(await values.count(), 0)
  }
  const reveal = async (name = '查看密码') => {
    await button(name).click()
    await master.fill('fixture-only')
    await button('验证并查看').click()
    await values.first().waitFor()
  }
  const blur = () => page.evaluate(() => window.dispatchEvent(new Event('blur')))
  const visibility = hidden => page.evaluate(hidden => {
    if (hidden) Object.defineProperty(document, 'hidden', { configurable:true, value:true })
    else delete document.hidden
    document.dispatchEvent(new Event('visibilitychange'))
    if (!hidden) window.dispatchEvent(new Event('focus'))
  }, hidden)
  const leave = async () => {
    await blur()
    await visibility(true)
    await page.locator('.shell.obscured').waitFor({state:'attached'})
    assert.equal(await values.first().isVisible(), false)
  }
  const resume = async () => {
    await visibility(false)
    await page.locator('.shell').waitFor()
  }
  const pendingReturn = async (elapsed = 0) => {
    await reveal()
    await leave()
    if (elapsed) await advance(elapsed)
    await page.evaluate(() => {
      const f = window.vaultTest
      f.holdResume = new Promise(resolve => { f.finishResume = resolve })
    })
    await visibility(false)
    assert.equal(await values.first().isVisible(), false)
  }
  const finishReturn = status => page.evaluate(status => {
    window.vaultTest.finishResume(status)
    delete window.vaultTest.holdResume
  }, status)
  const settings = async (english = false) => {
    await button(english ? 'Security and unlock' : '安全与解锁').click()
    await button(english ? 'Background protection' : '后台保护').click()
    const hide = page.getByRole('checkbox', {name:english
      ? 'Hide passwords immediately in the background' : '切到后台立即隐藏密码'})
    const delay = page.getByRole('combobox', {name:english
      ? 'Lock vault in the background' : '切到后台后锁定密码本'})
    const save = button(english ? 'Save and lock' : '保存并锁定')
    assert(await save.isDisabled())
    assert(await page.locator('dialog, .dialog-body').evaluateAll(nodes =>
      nodes.every(n => n.scrollWidth <= n.clientWidth + 1)))
    return {hide, delay, save}
  }

  await page.setViewportSize({width:1080, height:760})
  await page.goto('http://tauri.localhost/')
  await button('解锁').waitFor()
  await page.clock.pauseAt(new Date(await page.evaluate(() => Date.now() + 60000)))
  await unlock()
  await reveal()
  await leave()
  await values.first().waitFor({state:'detached'})
  await advance(29000)
  await resume()
  await advance(1000)
  await button('查看密码').waitFor()
  // The user returned at 29.9s. A slow IPC must keep the page covered,
  // but its response time is not part of the time spent in the background.
  await pendingReturn(29900)
  await advance(200)
  assert.equal(await page.evaluate(() => window.vaultTest.status), 'open')
  assert.equal(await page.locator('.shell.obscured').count(), 1)
  await finishReturn('open')
  await button('查看密码').waitFor()
  // Desktop blur can precede visibilitychange. Neither event gets to extend
  // the deadline even when the transition is reported more than once.
  await blur()
  await advance(20000)
  await leave()
  await advance(9000)
  assert.equal(await page.evaluate(() => window.vaultTest.status), 'open')
  await advance(1000)
  await locked()
  await visibility(false)
  // No timers run between these events. A foreground notification must check
  // the deadline before it can cancel a suspended background timer.
  await unlock()
  await leave()
  await page.clock.setSystemTime(new Date(await page.evaluate(() => Date.now() + 30000)))
  await visibility(false)
  await locked()
  console.log('PASS immediate default concealment, early return and 30 second lock from first background event')

  await page.setViewportSize({width:320, height:640})
  await unlock()
  const zh = await settings()
  assert(await zh.hide.isChecked())
  assert.equal(await zh.delay.inputValue(), '30')
  assert.deepEqual(await zh.delay.locator('option').evaluateAll(options => options.map(o => +o.value)),
    [0, 15, 30, 60, 120, 300])
  await zh.hide.uncheck()
  await zh.delay.selectOption('60')
  await master.fill('wrong-password')
  await zh.save.click()
  assert.match(await page.getByRole('alert').innerText(), /密码不正确/)
  assert.equal(await master.inputValue(), '')
  await master.fill('fixture-only')
  await zh.save.click()
  await locked()
  await unlock()
  await button('Switch to English').click()
  const en = await settings(true)
  assert.equal(await en.hide.isChecked(), false)
  assert.equal(await en.delay.inputValue(), '60')
  await en.delay.selectOption('0')
  await button('Cancel').click()
  await button('切换到简体中文').click()
  assert.deepEqual(await page.evaluate(() => ({...localStorage})), {'secret-vault.locale':'zh-CN'})
  console.log('PASS bilingual background settings, master check, save, re-unlock and cancel at 320px')

  await page.setViewportSize({width:1080, height:760})
  await reveal()
  await blur()
  assert(await values.isVisible(), 'An unfocused, visible desktop window honors the opt-out')
  await leave()
  await advance(14000)
  await resume()
  assert.equal(await values.innerText(), 'fixture-only')
  await button('复制密码').click()
  assert.deepEqual(await page.evaluate(() => window.vaultTest.copied), ['0','password','view-password'])
  await advance(1000)
  await values.first().waitFor({state:'detached'})
  // A suspended WebView may miss the timeout until after the wall deadline.
  await reveal()
  await leave()
  await page.clock.setSystemTime(new Date(await page.evaluate(() => Date.now() + 15000)))
  await resume()
  await values.first().waitFor({state:'detached'})
  for (const name of ['显示全部', '查看TOTP 原始密钥']) {
    await reveal(name)
    await leave()
    await values.first().waitFor({state:'detached'})
    await resume()
    assert.equal(await values.count(), 0)
  }
  console.log('PASS password-only opt-out retains original 15 second grant, including a suspended timer')

  await leave()
  await advance(59000)
  await resume()
  await button('查看密码').waitFor()
  await advance(240000)
  await leave()
  await advance(1000)
  await locked()
  await visibility(false)
  await unlock()
  await pendingReturn()
  await finishReturn('locked')
  await locked()
  console.log('PASS custom delay, earlier idle timeout and masked return until native validation')

  await unlock()
  await pendingReturn()
  await page.evaluate(() => window.vaultTest.handlers['vault-locked']())
  await locked()
  await unlock()
  await finishReturn('locked')
  await advance(60000)
  await button('查看密码').waitFor()
  assert.equal(await values.count(), 0)
  console.log('PASS native lock during resume and late status cannot affect a new session')

  const immediate = await settings()
  assert.equal(await immediate.hide.isChecked(), false)
  await immediate.delay.selectOption('0')
  await master.fill('fixture-only')
  await immediate.save.click()
  await locked()
  await page.evaluate(() => {
    Object.defineProperty(navigator, 'userAgent', {configurable:true, value:'Mozilla/5.0 (Linux; Android 15)'})
  })
  await unlock()
  // A permission sheet can take Android focus without hiding the WebView.
  await blur()
  await page.evaluate(() => window.dispatchEvent(new Event('focus')))
  await button('查看密码').waitFor()
  await reveal()
  await visibility(true)
  await locked()
  await visibility(false)
  await page.clock.resume()
  console.log('PASS Android focus-only sheet vs. hidden page, immediate lock overrides retained password')
}

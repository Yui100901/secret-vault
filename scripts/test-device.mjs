import assert from 'node:assert/strict'

// Script only the native replies. Keep simulated persistent state outside the
// WebView to exercise reloads without giving the UI a local lockout counter.
export async function testDevice(page) {
  const button = name => page.getByRole('button', { name, exact: true })
  const field = name => page.locator('[name=' + name + ']')
  const master = field('master')
  const setup = page.getByRole('checkbox')
  const dialog = page.locator('dialog')
  const welcome = page.locator('.welcome')
  const unlock = page.locator('.verify-device')
  const security = () => button('Security and unlock').click()
  const enter = async (key = 'fixture-only') => {
    await master.fill(key)
    await button('Unlock').click()
    await page.locator('.sidebar').waitFor()
  }
  const fits = async () => {
    assert.deepEqual(await page.locator('html, .welcome, .toolbar, dialog, .dialog-body')
      .evaluateAll(nodes => nodes.filter(n => n.scrollWidth > n.clientWidth + 1).map(n => n.className)), [])
  }
  const launch = async () => {
    await page.goto('http://tauri.localhost/?device')
    await welcome.waitFor()
  }
  const password = 'fixture-only'
  const capabilities = {platform:'android',availability:'available',enabled:false,blocked:false,failures:0}
  const device = {...capabilities}
  let initialized = false
  let result = 'cancel'
  const calls = []
  await page.exposeFunction('deviceFixture', r => {
    calls.push({op:r.op, version:r.version, suppliedMaster:Object.hasOwn(r,'master')})
    switch (r.op) {
      case 'status': return initialized ? 'locked' : 'empty'
      case 'deviceStatus': return device
      case 'create':
        initialized = true
        return null
      case 'unlock':
        if (r.master !== password) return {error:'AUTH'}
        device.blocked = false
        device.failures = 0
        return null
      case 'enableDevice':
      case 'disableDevice':
      case 'changeMaster':
        if (r.master !== password) return {error:'AUTH'}
        if (result === 'cancel') return {error:'CANCELLED'}
        device.enabled = r.op === 'enableDevice'
        return {}
      case 'unlockDevice':
        if (device.blocked || !device.enabled) return {error:'DEVICE_BLOCKED'}
        if (result === 'cancel') return {error:'CANCELLED'}
        if (result.startsWith('DEVICE_')) return {error:result}
        if (result === 'fail') {
          assert.notEqual(device.platform, 'android', 'Individual Android scans stay in the system prompt')
          device.blocked = ++device.failures >= 3
          return {error:device.blocked ? 'DEVICE_BLOCKED' : 'AUTH'}
        }
        if (result === 'success') device.failures = 0
        return {delayed:result === 'late'}
      default: return null
    }
  })
  await page.addInitScript(() => {
    if (location.search !== '?device') return
    // The host installs the ordinary test bridge before the first app module.
    document.addEventListener('readystatechange', () => {
      if (document.readyState !== 'interactive') return
      const bridge = window.__TAURI_INTERNALS__
      const original = bridge.invoke
      bridge.invoke = async (cmd, args) => {
        const r = args.request
        if (cmd !== 'vault') return original(cmd, args)
        // Force lock and status to resolve in the same task, before React
        // commits the intermediate loading screen. Cross-process fixture
        // calls would yield a task and make this regression timing-dependent.
        if (window.vaultTest.fastLock && (r.op === 'lock' || r.op === 'status')) {
          window.vaultTest.fastLock.push(r.op)
          return original(cmd, args)
        }
        const response = await window.deviceFixture(r)
        if (response?.error) throw response.error
        if (r.op === 'unlockDevice') {
          const state = await original(cmd, {request:{op:'unlock'}})
          if (response.delayed) await new Promise(next => { window.vaultTest.deviceFinish = next })
          return state
        }
        if (r.op === 'create') return {...await original(cmd,args),version:'created-v1'}
        return response ?? original(cmd, args)
      }
    })
  })
  await page.setViewportSize({width:320,height:680})
  await page.evaluate(() => localStorage.removeItem('secret-vault.locale'))
  await launch()
  await setup.check()
  await button('创建并设置快捷解锁').click()
  assert.equal(initialized, false)
  assert.equal(await master.evaluate(n => n.validity.valueMissing), true)
  await master.fill(password)
  await field('confirm').fill('wrong-password')
  await button('创建并设置快捷解锁').click()
  await page.getByText('两次输入的主密码不一致。').waitFor()
  assert.equal(initialized, false)
  await master.fill(password)
  await field('confirm').fill(password)
  await button('创建并设置快捷解锁').click()
  await page.getByText(/密码本已创建。请使用主密码/).waitFor()
  assert.equal(initialized, true)
  assert.equal(await unlock.count(), 0)
  assert.equal(await master.inputValue(), '')
  assert.deepEqual(calls.find(r=>r.op==='enableDevice'), {op:'enableDevice',version:'created-v1',suppliedMaster:true})
  await fits()
  console.log('PASS mandatory master password and canceled optional device setup keep the new vault accessible')

  initialized = false
  result = 'success'
  await launch()
  await button('导入已有账号').click()
  await setup.check()
  await master.fill(password)
  await field('confirm').fill(password)
  await button('创建并设置快捷解锁').click()
  await page.getByText(/解锁后继续导入/).waitFor()
  await button('使用系统生物识别（指纹等）解锁').click()
  await button('选择文件并导入').waitFor()
  await button('取消').click()
  await page.locator('.select-entry').first().click()
  await button('查看密码').click()
  await dialog.locator('[name=master]').waitFor()
  assert.equal(await dialog.locator('.verify-device').count(), 0)
  assert.equal(await page.locator('[data-secret-output]').count(), 0)
  assert.equal(calls.some(r => r.op === 'reveal'), false)
  await button('取消').click()
  await button('锁定密码本').click()
  await unlock.waitFor()
  await button('Switch to English').click()
  await fits()
  console.log('PASS first-run device enrollment retains import intent and never substitutes for master reauthentication')

  device.platform = 'windows'
  result = 'cancel'
  await launch()
  await button('Unlock with Windows Hello').click()
  await button('Unlock with Windows Hello').waitFor()
  await page.waitForFunction(() => !document.querySelector('.verify-device')?.disabled)
  assert.equal(device.failures, 0)
  assert.equal(await page.getByRole('alert').count(), 0)
  result = 'fail'
  for (const i of [1,2]) {
    await unlock.click()
    await page.getByText(new RegExp(i + ' failed attempt')).waitFor()
    await page.getByText(/Device verification failed/).waitFor()
  }
  await unlock.click()
  const blocked = page.getByText(/Quick unlock is paused/)
  await blocked.waitFor()
  assert.equal(await unlock.count(), 0)
  await page.reload()
  await blocked.waitFor()
  assert.equal(await unlock.count(), 0)
  await master.fill('wrong-master')
  await button('Unlock').click()
  await page.getByText(/Incorrect password/).waitFor()
  assert.equal(await unlock.count(), 0)
  await enter()
  assert.equal(device.failures, 0)
  assert(calls.filter(r=>r.op==='unlockDevice').every(r=>!r.suppliedMaster))
  await button('Lock vault').click()
  await unlock.waitFor()
  console.log('PASS canceled prompt, three failures, password-only mode across reload and recovery with the correct password')

  device.platform = 'android'
  // A pre-upgrade partial count is not the Android hardware's remaining budget.
  device.failures = 2
  await launch()
  await page.getByText(/Android controls retries/).waitFor()
  assert.equal(await page.getByText(/failed attempts|3 consecutive/).count(), 0)
  for (const [reason, help] of [
    ['DEVICE_COOLDOWN', /temporarily locked biometrics/],
    ['DEVICE_CREDENTIAL_REQUIRED', /Unlock your phone with its PIN/],
    ['DEVICE_KEY_INVALID', /quick unlock key is no longer valid/],
    ['DEVICE_COOLDOWN', /temporarily locked biometrics/],
  ]) {
    result = reason
    await unlock.click()
    await page.getByText(help).waitFor()
    assert.equal(await blocked.count(), 0)
    assert.equal(await unlock.isEnabled(), true)
    assert.equal(device.failures, 2)
    assert.equal(await page.locator('.sidebar').count(), 0)
    await fits()
  }
  result = 'success'
  await unlock.click()
  await page.locator('.sidebar').waitFor()
  await button('Lock vault').click()
  await unlock.waitFor()
  // Old builds could already have persisted a master-only gate.
  Object.assign(device, {blocked:true, failures:3})
  await page.reload()
  await blocked.waitFor()
  assert.equal(await unlock.count(), 0)
  await enter()
  await button('Lock vault').click()
  await unlock.waitFor()
  await button('切换到简体中文').click()
  await page.getByText(/重试次数和等待时间由手机系统决定/).waitFor()
  result = 'DEVICE_COOLDOWN'
  await unlock.click()
  await page.getByText(/手机系统暂时锁定了生物识别/).waitFor()
  await fits()
  assert.equal(await page.getByText(/已连续失败|连续 3 次/).count(), 0)
  assert.equal(await unlock.isEnabled(), true)
  await button('Switch to English').click()
  await enter()
  await button('Lock vault').click()
  await unlock.waitFor()
  result = 'DEVICE_CREDENTIAL_REQUIRED'
  await unlock.click()
  await page.getByText(/Unlock your phone with its PIN/).waitFor()
  assert.equal(await blocked.count(), 0)
  assert.equal(device.failures, 0)
  console.log('PASS Android-managed retry, cooldown, phone credential, stale key and legacy master recovery in both languages')

  device.platform = 'windows'
  await launch()
  result = 'success'
  await unlock.click()
  await security()
  await button('Disable Windows Hello').click()
  await master.fill('incorrect')
  await button('Confirm and lock').click()
  await page.getByText(/Incorrect password/).waitFor()
  assert(device.enabled)
  await master.fill(password)
  await button('Confirm and lock').click()
  await welcome.waitFor()
  assert.equal(device.enabled, false)
  await enter()
  await security()
  await button('Enable Windows Hello').click()
  await fits()
  result = 'cancel'
  await master.fill(password)
  await button('Confirm and lock').click()
  await button('Confirm and lock').waitFor()
  assert.equal(await master.inputValue(), '')
  assert.equal(device.enabled, false)
  await master.fill('draft')
  await button('Cancel').click()
  await security()
  await button('Enable Windows Hello').click()
  assert.equal(await master.inputValue(), '')
  result = 'success'
  await master.fill(password)
  await button('Confirm and lock').click()
  await unlock.waitFor()
  assert(device.enabled)
  await enter()
  await security()
  await button('Change master password').click()
  await page.getByText(/turns off quick unlock/).waitFor()
  await master.fill(password)
  await field('password').fill('another-master')
  await field('repeat').fill('another-master')
  await dialog.locator('.primary').click()
  await welcome.waitFor()
  assert.equal(device.enabled, false)
  for (const op of ['disableDevice','enableDevice','changeMaster']) {
    assert.deepEqual(calls.filter(r=>r.op===op).at(-1),{op,version:'review-v1',suppliedMaster:true})
  }
  console.log('PASS settings verify the master password and bind device changes and password rotation to the reviewed session')

  Object.assign(device, capabilities, {platform:'macos',enabled:true})
  result = 'late'
  await launch()
  await button('Unlock with Touch ID').click()
  await page.waitForFunction(() => !!window.vaultTest.deviceFinish)
  // Release a delayed success immediately after revocation. The old dialog
  // must never open the vault, even before the new lock screen has mounted.
  const beforeLock = calls.length
  await page.evaluate(() => {
    const f = window.vaultTest
    f.oldWelcome = document.querySelector('.welcome')
    f.flashes = 0
    f.observer = new MutationObserver(entries => {
      for (const entry of entries) {
        for (const node of entry.addedNodes) {
          if (node.matches?.('.shell') || node.querySelector?.('.shell')) f.flashes++
        }
      }
    })
    f.observer.observe(document.body, {childList:true, subtree:true})
    f.fastLock = []
    f.handlers['vault-locked']()
    f.deviceFinish()
  })
  await page.waitForFunction(() => !window.vaultTest.oldWelcome.isConnected)
  await page.locator('.verify-device:enabled').waitFor()
  assert.deepEqual(await page.evaluate(() => {
    const calls = window.vaultTest.fastLock
    delete window.vaultTest.fastLock
    return calls
  }), ['lock','status'])
  assert.deepEqual(calls.slice(beforeLock).map(c=>c.op), ['deviceStatus'])
  assert.equal(await page.evaluate(() => {
    window.vaultTest.observer.disconnect()
    return window.vaultTest.flashes
  }), 0)
  assert.equal(await page.locator('.shell').count(), 0)
  await enter()
  await security()
  await button('Disable Touch ID').waitFor()
  await fits()
  await button('Close').click()
  await button('Lock vault').click()
  await welcome.waitFor()
  await unlock.waitFor()
  await master.fill('draft')
  Object.assign(device, {availability:'notEnrolled'})
  await page.evaluate(() => {
    Object.defineProperty(document, 'hidden', { configurable:true, value:true })
    document.dispatchEvent(new Event('visibilitychange'))
    delete document.hidden
    document.dispatchEvent(new Event('visibilitychange'))
  })
  assert.equal(await master.inputValue(), '')
  await page.getByText(/Set up Touch ID in system settings/).waitFor()
  assert.equal(await unlock.count(), 0)
  Object.assign(device,{availability:'available'})
  await button('Retry').click()
  await unlock.waitFor()
  Object.assign(device,{availability:'unavailable'})
  await launch()
  await page.getByText(/Device verification is unavailable/).waitFor()
  await enter()
  await security()
  await button('Disable Touch ID').waitFor()
  assert.deepEqual(await page.evaluate(()=>({...localStorage})), {'secret-vault.locale':'en'})
  console.log('PASS stale device callback after lock, status refresh, missing biometrics and unavailable hardware fallback')
}

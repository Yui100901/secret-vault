import assert from 'node:assert/strict'

// Chromium cannot invoke a phone's password manager in these tests. Mock
// only the native lifecycle and the browser's autofill marker. Real trusted
// input, validation and the save path still run inside the editor.
export async function testAndroidFill(page) {
  const button = name => page.getByRole('button', { name, exact: true })
  const form = page.locator('dialog[open] form')
  const field = name => form.locator('[name=' + name + ']')
  const count = () => page.evaluate(() => window.vaultTest.writes.length)
  const open = async (android = true, en = false) => {
    await page.goto('http://tauri.localhost/?fill')
    await page.evaluate(android => {
      if (android) Object.defineProperty(navigator, 'userAgent', {value: 'Android WebView'})
      const match = HTMLInputElement.prototype.matches
      HTMLInputElement.prototype.matches = function (selector) {
        if (selector === ':-webkit-autofill') return this.hasAttribute('data-fixture-fill')
        return match.call(this, selector)
      }
      const ipc = window.__TAURI_INTERNALS__
      const invoke = ipc.invoke
      window.vaultTest.writes = []
      ipc.invoke = (command, args) => {
        if (args?.request?.op === 'save') window.vaultTest.writes.push(args.request)
        return invoke(command, args)
      }
    }, android)
    if (en) await page.locator('.language-switch').click()
    await page.locator('[name=master]').fill('fixture')
    await button(en ? 'Unlock' : '解锁').click()
    await button(en ? 'New' : '新增').click()
    await field('name').waitFor()
  }
  const begin = async (ticket = 1, focus = 'name') => {
    await field(focus).focus()
    return page.evaluate(detail => !document.dispatchEvent(
      new CustomEvent('vault-fill-start', {detail, cancelable: true})), ticket)
  }
  const resume = (ticket = 1) => page.evaluate(detail => {
    document.dispatchEvent(new CustomEvent('vault-fill-return', {detail}))
  }, ticket)
  const fill = async (key, text) => {
    await field(key).evaluate(el => {
      el.setAttribute('data-fixture-fill', '')
      el.dispatchEvent(new KeyboardEvent('keydown', {bubbles:true}))
    })
    await field(key).fill(text)
  }
  const pair = async (name = 'test@example.invalid', key = 'name') => {
    await fill(key, name)
    await fill('password', ' demo ')
  }
  const paused = () => page.evaluate(() => window.dispatchEvent(new Event('blur')))
  const tick = () => page.waitForTimeout(230)
  // A pre-existing manager suggestion without a matching native round trip
  // must never submit a manually opened editor.
  await open()
  await pair()
  await tick()
  assert.equal(await count(), 0)
  await open()
  await field('name').fill('Draft name')
  await field('note').fill('Draft note')
  assert.equal(await begin(), true)
  await paused()
  await resume()
  await pair()
  await resume()
  await form.waitFor({state:'detached'})
  assert.equal(await count(), 1)
  const [write] = await page.evaluate(() => window.vaultTest.writes)
  assert(!write.id)
  assert.equal(write.version, 'review-v1')
  assert.equal(write.draft.name, 'Draft name')
  assert.equal(write.draft.note, 'Draft note')
  assert.equal(write.draft.username, 'test@example.invalid')
  assert.equal(write.draft.password, ' demo ')
  await open()
  assert.equal(await begin(2, 'username'), true)
  await pair('second', 'username')
  await resume(1)
  await tick()
  assert.equal(await count(), 0)
  await resume(2)
  await form.waitFor({state:'detached'})
  assert.equal(await count(), 1)
  console.log('PASS Android picker adds once in either callback order, preserving the name, note and password spaces')

  await open()
  await field('name').fill('Saved draft')
  await field('password').fill('draft-only')
  assert.equal(await begin(), true)
  await paused()
  await resume()
  assert.equal(await field('password').inputValue(), 'draft-only')
  await field('username').fill('typed')
  await field('password').fill('edited')
  await tick()
  assert.equal(await count(), 0)
  assert.equal(await field('name').inputValue(), 'Saved draft')
  assert.equal(await begin(2), true)
  await resume(2)
  await pair()
  await form.getByRole('alert').filter({hasText:'冲突'}).waitFor()
  assert.equal(await count(), 0)
  assert.equal(await field('name').inputValue(), 'Saved draft')
  await open()
  assert.equal(await begin(), true)
  await pair('DEMO')
  await resume()
  await form.getByRole('alert').filter({hasText:'冲突'}).waitFor()
  assert.equal(await count(), 0)
  await button('保存账号').click()
  await form.waitFor({state:'detached'})
  assert.equal(await count(), 1)
  await open()
  await field('name').fill('Keep this title')
  assert.equal(await begin(), true)
  await pair()
  await fill('username', 'different')
  await resume()
  await form.getByRole('alert').filter({hasText:'冲突'}).waitFor()
  assert.equal(await field('name').inputValue(), 'Keep this title')
  assert.equal(await count(), 0)
  await open(true, true)
  assert.equal(await begin(), true)
  await fill('name', 'login-only')
  await resume()
  await form.getByRole('alert').filter({hasText:'did not fill'}).waitFor()
  assert.equal(await field('name').inputValue(), '')
  assert.equal(await field('username').inputValue(), 'login-only')
  assert.equal(await count(), 0)
  await page.evaluate(() => localStorage.removeItem('secret-vault.locale'))
  console.log('PASS Android cancellation, manual typing, conflicts and incomplete results require explicit save')

  await open()
  assert.equal(await begin(1, 'email'), false)
  await pair()
  await resume()
  await tick()
  assert.equal(await count(), 0)
  assert.equal(await begin(3), true)
  await page.evaluate(() => {
    for (const el of document.querySelectorAll('input[data-login]')) {
      el.dispatchEvent(new Event('input', {bubbles:true}))
    }
  })
  await resume(3)
  await tick()
  assert.equal(await form.getByRole('alert').count(), 0)
  assert.equal(await count(), 0)
  await open()
  assert.equal(await begin(), true)
  await pair()
  await page.evaluate(() => window.vaultTest.handlers['vault-locked']())
  await button('解锁').waitFor()
  await resume()
  await tick()
  assert.equal(await count(), 0)
  await open()
  assert.equal(await begin(), true)
  await pair()
  await page.evaluate(() => {
    Object.defineProperty(document, 'hidden', {value:true})
    document.dispatchEvent(new Event('visibilitychange'))
  })
  await resume()
  await button('解锁').waitFor()
  assert.equal(await count(), 0)
  console.log('PASS unrelated fields, synthetic events, native lock and backgrounding discard late fills')

  await open()
  const lines = 'one\r\ntwo\rthree\nfour'
  await field('password').evaluate((el, text) => {
    const clipboardData = new DataTransfer()
    clipboardData.setData('text/plain', text)
    el.dispatchEvent(new ClipboardEvent('paste', {bubbles:true, cancelable:true, clipboardData}))
  }, lines)
  await button('保存账号').click()
  await form.waitFor({state:'detached'})
  assert.equal(await page.evaluate(() => window.vaultTest.saved.password), lines)
  await open(false)
  assert.equal(await form.locator('textarea[name=password]').count(), 1)
  assert.equal(await begin(), false)
  await button('取消').click()
  await page.setViewportSize({width:1080, height:760})
  await page.evaluate(() => Object.defineProperty(navigator, 'userAgent', {value:'Android'}))
  await button('编辑').click()
  assert.equal(await form.locator('textarea[name=password]').count(), 1)
  assert.equal(await begin(), false)
  await page.setViewportSize({width:360, height:740})
  console.log('PASS multiline password paste, desktop add and Android edit keep manual save behavior')

  await page.goto('http://tauri.localhost/?guide-fill')
  for (const heading of ['从 Android 系统密码保险箱新增', 'Add a login from your Android password manager']) {
    await page.locator('.guide-link').click()
    await page.locator('.guide-nav select').selectOption('1')
    await page.getByRole('heading', {name:heading}).waitFor()
    const article = page.locator('.guide-text')
    assert.match(await article.innerText(), /90/)
    assert(await article.evaluate(el => el.scrollWidth <= el.clientWidth + 1))
    await page.locator('.dialog-head button').click()
    await page.locator('.language-switch').click()
  }
  await page.evaluate(() => localStorage.removeItem('secret-vault.locale'))
  console.log('PASS both offline guides show the Android picker instructions on a narrow screen')
}

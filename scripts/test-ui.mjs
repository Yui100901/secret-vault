// Chromium layout and input regression tests. All native calls are simulated.
import { chromium } from 'playwright-core'
import { readFile } from 'node:fs/promises'
import { extname } from 'node:path'
import assert from 'node:assert/strict'
import { testDevice } from './test-device.mjs'
import { testQuickTotp } from './test-quick-totp.mjs'
import { testTotp } from './test-totp.mjs'
import { testLanguages } from './test-languages.mjs'
import { testAuthorization } from './test-authorization.mjs'
import { testBackground } from './test-background.mjs'
import { testDaily } from './test-daily.mjs'
import { testTransfer } from './test-transfer.mjs'
import { testAndroidFill } from './test-autofill.mjs'

const browser = await chromium.launch({
  headless: true,
  args: ['--disable-dev-shm-usage'],
  ...(process.env.SV_CHROME ? { executablePath: process.env.SV_CHROME } : { channel: 'chrome' }),
})
try {
  const ctx = await browser.newContext({
    viewport: { width: 360, height: 740 },
    hasTouch: true,
    isMobile: true,
  })
  const page = await ctx.newPage()
  page.setDefaultTimeout(5000)
  const errors = []
  page.on('pageerror', (e) => errors.push(e.name))
  await page.route('http://tauri.localhost/**', async (route) => {
    const path = new URL(route.request().url()).pathname
    try {
      const f = path === '/' ? '/index.html' : path
      await route.fulfill({
        body: await readFile('dist' + f),
        contentType: { '.html': 'text/html', '.css': 'text/css', '.js': 'application/javascript', '.png': 'image/png' }[
          extname(f)
        ],
      })
    } catch {
      await route.fulfill({ status: 404 })
    }
  })
  await page.addInitScript(() => {
    window.vaultTest = { handlers: {}, status: location.search === '?create' ? 'empty' : 'locked' }
    const fixture = window.vaultTest
    const entries = Array.from({ length: 23 }, (_, id) => ({
      name: '示例账号 ' + id,
      aliases: [],
      urls: ['https://example.test'],
      username: '测试',
      email: '',
      phone: '',
      note: '',
      id: String(id),
      hasPassword: true,
      hasTotp: true,
      hasSensitiveNote: true,
      keyLabels: ['应用密钥'],
      fields: id===11?[{label:'颜色',value:'蓝',sensitive:false}]:[],
      backupCount: 2, loginLinks: id === 11 ? [{provider:'GitHub', accountId:'2'}] : [], sensitiveFields: [],
      updatedAt: '2026-12-13T00:00:00Z',
    }))
    entries[11].urls = ['https://example.test/login', 'https://example.test/' + 'a'.repeat(120)]
    Object.assign(entries[5], { name: 'Microsoft', username: 'demo', email: 'personal@example.test',
      urls: ['https://personal.example.test'], aliases: ['个人邮箱'] })
    Object.assign(entries[6], { name: 'Microsoft', username: 'demo', email: 'work@example.test' })
    entries[7].name = 'long-' + 'b'.repeat(120)
    const state = {
      version:'review-v1',
      entries,
      layout: {
        allIds: entries.map((e) => e.id),
        favoriteIds: [],
        allMode: 'manual',
        favoritesMode: 'manual',
      },
    }
    window.__TAURI_INTERNALS__ = {
      transformCallback: (f) => f,
      invoke: async (cmd, a) => {
        if (cmd === 'plugin:event|listen') {
          fixture.handlers[a.event] = a.handler
          return 1
        }
        if (cmd === 'plugin:event|unlisten') {
          delete fixture.handlers[a.event]
          return
        }
        const r = a.request
        switch (r.op) {
          case 'deviceStatus':
            return fixture.device ?? { platform:'linux', availability:'unsupported', enabled:false, blocked:false, failures:0 }
          case 'status':
            if (fixture.status === 'open' && fixture.holdResume) return fixture.holdResume
            return fixture.status
          case 'setBackground':
            if (r.version !== state.version) throw 'CONFLICT'
            if (r.master !== 'fixture-only') throw 'AUTH'
            state.background = structuredClone(r.settings)
            fixture.status = 'locked'
            return
          case 'create':
            fixture.status = 'open'
            return { entries: [], layout: { ...state.layout, allIds: [] } }
          case 'unlock':
            if (fixture.failure) throw fixture.failure
            fixture.status = 'open'
            if (fixture.slow) await new Promise((res) => (fixture.resume = res))
            return state
          case 'lock':
            fixture.status = 'locked'
            return
          case 'totp':
            return { code: '001236', expiresAt: Math.floor(Date.now() / 1000) + 30 }
          case 'reveal': {
            const values = [['password','fixture-only'],['key:0','key-only'],['totp','seed-only'],
              ['backup:0','0001'],['backup:1','0002'],['sensitiveNote','fixture-note']]
            const all = r.field === 'all'
            const result = { token:'view-' + r.field, expiresAt:Date.now() + (fixture.ttl || (all ? 120000 : 15000)),
              values:values.filter(([f]) => all || r.field === f || (r.field === 'backupCodes' && f.startsWith('backup:'))) }
            if (fixture.delayView) await new Promise(res => (fixture.finishView = res))
            return result
          }
          case 'conceal':
            return
          case 'copyVisible':
            fixture.copied = [r.id,r.field,r.token]
            return
          case 'copy':
            fixture.copied = [r.id, r.field]
            return
          case 'openWebsite':
            fixture.website = [r.id,r.position]
            return
          case 'reviewTotp':
            if (r.input === 'invalid') throw 'INVALID'
            return r.input.startsWith('otpauth://')
              ? {issuer:'Example',account:'alice',algorithm:'SHA256',digits:8,period:60,token:null}
              : {issuer:'',account:'',algorithm:'SHA1',digits:6,period:30,token:null}
          case 'scanTotp': {
            if (r.version !== state.version) throw 'CONFLICT'
            window.dispatchEvent(new Event('blur'))
            if (fixture.scanMode === 'cancel') throw 'CANCELLED'
            if (fixture.scanMode === 'invalid') throw 'INVALID'
            const late = fixture.scanMode === 'delay'
            if (late) await new Promise(resolve => { fixture.finishScan = resolve })
            return {issuer:'Example',account:'alice',algorithm:'SHA256',digits:8,period:60,
              token:late ? 'scan-late' : r.id ? 'scan-edit' : 'scan-new'}
          }
          case 'dismissTotp':
            fixture.dismissed = r.token
            return
          case 'save':
            fixture.totpToken = r.totpToken
            fixture.savedVersion = r.version
            fixture.saved = r.draft
            return state
          case 'sort':
            state.layout.allMode = r.mode
            return state
          case 'touch':
            return
          case 'snapshot': fixture.backupVersion=r.version; return
          case 'prepareRestore': return 'verified-rollback'
          case 'reviewRestore':
            fixture.restoring = {version:r.version,permit:r.permit}
            if (fixture.delayReview) await new Promise(resolve => { fixture.finishReview = resolve })
            return {token:'verified-snapshot',accounts:3}
          case 'confirmRestore':
            fixture.replaced=r.confirmed && r.token==='verified-snapshot'
            fixture.status='locked'
            return
          case 'cancelRestore':
            fixture.cancelledRestore = r.token
            return
          case 'confirmImport':
            fixture.decision = r
            return {state,added:2,skipped:0}
          case 'dismissImport': return
          case 'exportFile':
            fixture.exported = r
            return
          case 'importFile':
            if (fixture.importResult) return {state, ...fixture.importResult}
            await new Promise((res, rej) => (fixture.cancel = () => rej('CANCELLED')))
            return
          default:
            throw Error('Unhandled ' + r.op)
        }
      },
    }
    window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener: () => {} }
  })
  await testAndroidFill(page)
  await page.goto('http://tauri.localhost/')

  const btn = (name) => page.getByRole('button', { name, exact: true })
  const master = page.locator('[name=master]')
  const back = async (handled = true) => {
    const unhandled = await page.evaluate(() =>
      document.dispatchEvent(new Event('vault-back', { bubbles: true, cancelable: true })))
    assert.equal(unhandled, !handled, 'Android Back consumption')
  }
  const nativeLock = () => page.evaluate(() => window.vaultTest.handlers['vault-locked']())
  const locked = () => page.getByRole('heading', { name: '解锁密码本' }).waitFor()
  const unlock = async () => {
    await master.fill('fixture-only')
    await btn('解锁').click()
    await page.locator('.sidebar').waitFor()
  }
  const assertFit = async () => {
    const r = await page.evaluate(() => [document.documentElement.scrollWidth, window.innerWidth])
    assert(r[0] <= r[1], r.join('>'))
  }
  await locked()
  await back(false)
  await unlock()
  await assertFit()
  for (const [width, height] of [
    [320, 640],
    [346, 640],
    [360, 255],
    [740, 350],
    [780, 380],
    [790, 420],
    [992, 620],
    [360, 740],
  ]) {
    await page.setViewportSize({ width, height })
    await page.waitForTimeout(50)
    await assertFit()
    const fits = await page.evaluate(() => {
      let t = document.querySelector('.toolbar')
      return t.scrollWidth <= t.clientWidth
    })
    assert(fits, 'toolbar should fit width ' + width)
  }
  console.log('PASS viewport checks')
  await page.locator('.account-list').evaluate((n) => (n.scrollTop = 750))
  await page.locator('.select-entry').nth(11).click()
  await page.locator('.otp-line strong').waitFor()
  await btn('查看密码').click()
  await back()
  await page.locator('dialog').waitFor({ state: 'detached' })
  await btn('查看密码').click()
  await master.fill('fixture-only')
  await btn('验证并查看').click()
  await page.locator('.revealed').waitFor()
  await btn('复制密码').click()
  assert.deepEqual(await page.evaluate(() => window.vaultTest.copied), ['11','password','view-password'])
  assert.equal(await page.locator('dialog').count(), 0)
  await back()
  await page.locator('.revealed').waitFor({ state: 'detached' })
  await page.locator('.detail-pane').waitFor()
  const showAll = async () => {
    await btn('显示全部').click()
    await master.fill('fixture-only')
    await btn('验证并查看').click()
    await btn('立即隐藏').waitFor()
  }
  await showAll()
  await assertFit()
  assert.equal(await page.locator('.revealed').count(), 6)
  await btn('复制第 2 条备用码').click()
  assert.deepEqual(await page.evaluate(() => window.vaultTest.copied), ['11','backup:1','view-all'])
  await btn('立即隐藏').click()
  assert.equal(await page.locator('.revealed').count(), 0)
  await btn('复制密码').click()
  await btn('验证并复制').waitFor()
  await btn('取消').click()
  for (const width of [320, 1170, 360]) {
    await page.setViewportSize({width, height:740})
    const links = page.locator('.account .inline-link')
    await links.first().waitFor()
    assert.equal(await links.count(), 3)
    assert(await links.evaluateAll(nodes => nodes.every(node => {
      const label = node.previousElementSibling.getBoundingClientRect()
      const link = node.getBoundingClientRect()
      const group = node.closest('.group')
      return label.bottom < link.top && link.left === label.left &&
        node.scrollWidth <= node.clientWidth && link.right <= node.parentElement.getBoundingClientRect().right &&
        group.scrollWidth <= group.clientWidth
    })), 'stacked link labels and wrapped URLs at ' + width)
  }
  await btn('复制网址 1').click()
  assert.deepEqual(await page.evaluate(() => window.vaultTest.copied), ['11','url:0'])
  assert.equal(await page.evaluate(() => window.vaultTest.website), undefined)
  await page.getByRole('button', {name:/^打开网址 2 /}).click()
  assert.deepEqual(await page.evaluate(() => window.vaultTest.website), ['11',1])
  console.log('PASS stacked website and relationship labels, long URLs, separate copy and open')
  await showAll()
  await page.evaluate(() => window.dispatchEvent(new Event('blur')))
  await page.locator('.revealed').first().waitFor({state:'detached'})
  await page.evaluate(() => window.dispatchEvent(new Event('focus')))
  await page.evaluate(() => { window.vaultTest.delayView = true })
  await btn('显示全部').click()
  await master.fill('fixture-only')
  await btn('验证并查看').click()
  await page.waitForFunction(() => !!window.vaultTest.finishView)
  await page.evaluate(() => window.dispatchEvent(new Event('blur')))
  await page.locator('dialog').waitFor({state:'detached'})
  await page.evaluate(() => {
    window.vaultTest.delayView = false
    window.vaultTest.finishView()
    window.dispatchEvent(new Event('focus'))
  })
  await btn('显示全部').waitFor()
  assert.equal(await page.locator('.revealed').count(), 0)
  await page.evaluate(() => window.vaultTest.ttl = 450)
  await showAll()
  await page.locator('.revealed').first().waitFor({state:'detached'})
  await page.evaluate(() => window.vaultTest.ttl = 0)
  for (const [width,height] of [[360,740],[1170,840]]) {
    await page.setViewportSize({width,height})
    await page.getByText('蓝',{exact:true}).waitFor()
    await btn('编辑').click()
    const raw='  00042\n\n  abc  '
    const password=page.locator('dialog textarea[name=password]')
    await password.fill(raw)
    assert.equal(await password.evaluate(n=>getComputedStyle(n).webkitTextSecurity),'disc')
    await btn('移除已保存的应用密钥 1').click()
    await btn('撤销移除应用密钥 1').click()
    await btn('移除已保存的应用密钥 1').click()
    await btn('移除已保存的密码').click()
    assert(await password.isDisabled())
    await btn('撤销移除密码').click()
    await btn('添加自定义字段').click()
    await page.locator('[name=fieldLabel1]').fill('secret')
    await page.locator('[name=fieldValue1]').fill(raw)
    await btn('保存账号').click()
    await master.fill('fixture-only')
    await btn('验证并保存').click()
    await page.locator('dialog').waitFor({state:'detached'})
    const edits=await page.evaluate(()=>window.vaultTest.saved)
    assert.equal(await page.evaluate(()=>window.vaultTest.savedVersion),'review-v1')
    assert.deepEqual(edits.removeKeys,[0])
    assert.equal(edits.password,raw)
    assert.equal(edits.fieldEdits[1].value,raw)
    assert(edits.fieldEdits[1].sensitive)
    console.log('PASS '+width+' explicit removal, masked multiline credentials and custom fields')
    await btn('编辑').click()
    await btn('管理备用码').click()
    await page.locator('[name=previewMaster]').fill('fixture-only')
    await btn('查看备用码').click()
    await page.locator('.backup-list .revealed').first().waitFor()
    const first = await page.locator('.backup-list .revealed').first().textContent()
    assert(first)
    await btn('删除第 1 条备用码').click()
    await btn('取消').click()
    await btn('显示全部').waitFor()
    assert.equal(await page.locator('.revealed').count(),0)
    await btn('编辑').click()
    await btn('添加登录方式').click()
    await page.locator('[list=providers]').last().fill('Microsoft')
    const rows = page.locator('.login-editor')
    const input = rows.last().getByRole('combobox', {name:'搜索关联账号'})
    const choices = rows.last().getByRole('option')
    await input.tap()
    assert.equal(await choices.count(), 22) // the edited account is excluded
    assert.match(await choices.first().textContent(), /personal@example.test/)
    await input.fill('long-')
    assert(await choices.first().evaluate(node => node.scrollWidth <= node.clientWidth))
    await btn('清空关联账号搜索').tap()
    assert.equal(await choices.count(), 22)
    await input.fill('示例账号 11')
    await page.getByText('没有匹配的账号').waitFor()
    await input.press('Enter')
    assert.equal(await page.locator('dialog[open]').count(), 1)
    await input.fill('MICROsoft')
    assert.equal(await choices.count(), 2)
    await input.press('ArrowDown')
    await input.press('Enter')
    const selected = rows.last().locator('.picker-selected')
    await selected.filter({hasText:'work@example.test'}).waitFor()
    await selected.click()
    await input.fill('个人邮箱')
    assert.equal(await choices.count(), 1)
    await input.press('Escape')
    await selected.filter({hasText:'work@example.test'}).waitFor()
    await rows.last().locator('.picker-selected:focus').waitFor()
    await selected.click()
    await back()
    await selected.filter({hasText:'work@example.test'}).waitFor()
    await rows.first().locator('.picker-selected').click()
    await rows.first().getByRole('combobox',{name:'搜索关联账号'}).fill('Microsoft')
    await selected.click()
    await input.fill('个人邮箱')
    await choices.first().click()
    await selected.filter({hasText:'personal@example.test'}).waitFor()
    await rows.last().getByRole('button',{name:'解除关联'}).click()
    if (width === 360) await page.setViewportSize({width, height:244})
    await input.fill('personal.example.test')
    assert(await input.evaluate(node => node.getBoundingClientRect().top > 0))
    assert(await choices.first().evaluate(node => node.getBoundingClientRect().bottom < window.innerHeight))
    await choices.filter({hasText:'personal@example.test'}).tap()
    await page.setViewportSize({width,height})
    await selected.filter({hasText:'personal@example.test'}).waitFor()
    await rows.first().locator('.picker-selected').filter({hasText:'示例账号 2'}).waitFor()
    await btn('添加登录方式').click()
    await page.locator('[list=providers]').last().fill('自定义 SSO')
    assert(await page.locator('dialog').evaluate(node => node.scrollWidth <= node.clientWidth))
    await btn('整组替换').click()
    await page.locator('[name=backupCodes]').fill('0012-23\n\n000-00')
    await btn('保存账号').click()
    await master.fill('fixture-only')
    await btn('验证并保存').click()
    await page.locator('dialog').waitFor({state:'detached'})
    const result = await page.evaluate(() => window.vaultTest.saved)
    assert.deepEqual(result.backupCodes,['0012-23','000-00'])
    assert.deepEqual(result.removeBackups,[])
    assert.deepEqual(result.loginLinks,[{provider:'GitHub',accountId:'2'},{provider:'Microsoft',accountId:'5'},
      {provider:'自定义 SSO',accountId:null}])
    console.log('PASS '+width+' backup edits, account search, change, cancel, unlink and save')
  }
  await page.setViewportSize({width:360,height:740})
  await btn('编辑').click()
  await btn('管理备用码').click()
  await btn('删除第 1 条备用码').click()
  await btn('撤销删除第 1 条备用码').click()
  await btn('删除第 2 条备用码').click()
  await assertFit()
  await btn('保存账号').click()
  await master.fill('fixture-only')
  await btn('验证并保存').click()
  await page.locator('dialog').waitFor({ state:'detached' })
  assert.deepEqual(await page.evaluate(() => window.vaultTest.saved.removeBackups),[1])
  await showAll()
  await page.locator('.relations button').first().click()
  await page.getByRole('heading',{name:'示例账号 2',exact:true}).waitFor()
  assert.equal(await page.locator('.revealed').count(), 0)
  await page.locator('.relations button').first().click()
  await page.getByRole('heading',{name:'示例账号 11',exact:true}).waitFor()
  assert.equal(await page.locator('.revealed').count(), 0)
  console.log('PASS account grants, copy scope, timeout, links, individual backup edits and browser request')
  await back()
  await page.locator('.sidebar').waitFor()
  assert((await page.locator('.account-list').evaluate((n) => n.scrollTop)) > 300)
  await back()
  await locked()
  console.log('PASS layered Android Back, retained list position, lock')
  await unlock()
  await page.keyboard.press('Meta+n')
  await page.locator('[name=name]').waitFor()
  await page.setViewportSize({ width: 360, height: 244 })
  await page.locator('[name=sensitiveNote]').fill('sample-note')
  await page.evaluate(() => window.dispatchEvent(new Event('blur')))
  assert.equal(await page.locator('[name=sensitiveNote]').inputValue(), '')
  await page.evaluate(() => window.dispatchEvent(new Event('focus')))
  await btn('保存账号').scrollIntoViewIfNeeded()
  await assertFit()
  await back()
  await page.setViewportSize({ width: 360, height: 740 })
  await page.locator('.select-entry').first().click()
  await page.keyboard.press('Meta+f')
  await page.waitForFunction(() => document.activeElement.getAttribute('aria-label') === '搜索账号')
  await page.keyboard.press('Meta+l')
  await locked()
  console.log('PASS responsive controls, blur and macOS shortcuts')
  await unlock()
  await btn('导入账号').click()
  await btn('选择文件并导入').click()
  await page.waitForFunction(() => typeof window.vaultTest.cancel === 'function')
  await back()
  await page.locator('dialog').waitFor()
  await page.evaluate(() => window.vaultTest.cancel())
  await btn('选择文件并导入').waitFor()
  await back()
  await page.locator('dialog').waitFor({ state: 'detached' })
  await nativeLock()
  await locked()
  await page.evaluate(() => (window.vaultTest.slow = true))
  await master.fill('fixture-only')
  await btn('解锁').click()
  await page.waitForFunction(() => !!window.vaultTest.resume)
  await nativeLock()
  await locked()
  await page.evaluate(() => window.vaultTest.resume())
  await page.waitForTimeout(150)
  await locked()
  console.log('PASS cancel, native lock and stale unlock denial')
  await testTotp(page)
  await testDaily(page)
  await testTransfer(page)
  await testLanguages(page, back)
  await testAuthorization(page, back)
  await testBackground(page)
  await testQuickTotp(page)
  await testDevice(page)
  assert.deepEqual(errors, [])
} finally {
  await browser.close()
}

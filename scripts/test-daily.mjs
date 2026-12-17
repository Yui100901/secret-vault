import assert from 'node:assert/strict'

// Reuse the offline Tauri harness. This page only simulates the IPC responses.
// SQLite persistence, authentication and transfer are exercised in daily.rs.
export async function testDaily(page) {
  const button = name => page.getByRole('button', {name, exact:true})
  const rows = page.locator('.list-row')
  const search = page.locator('.sidebar .search input')
  const mode = page.locator('.sort select')
  const sortBy = async value => {
    await mode.selectOption(value)
    // Sorting is persisted over IPC. Wait for the list to reflect the
    // acknowledged mode, not just the browser's transient select value.
    await page.waitForFunction(expected => {
      const select = document.querySelector('.sort select')
      return !select.disabled && select.value === expected &&
        Boolean(document.querySelector('.moves')) === (expected === 'manual')
    }, value)
  }
  const dialog = page.locator('dialog')
  const master = page.locator('[name=master]')
  await page.setViewportSize({width:360, height:720})
  await page.evaluate(() => localStorage.removeItem('secret-vault.locale'))
  await page.goto('http://tauri.localhost/')
  await master.waitFor()
  await page.evaluate(() => {
    const bridge = window.__TAURI_INTERNALS__
    const original = bridge.invoke
    let state
    bridge.invoke = async (cmd, args) => {
      const r = args.request
      if (r?.op === 'unlock') {
        const source = await original(cmd, args)
        const entries = Array.from({length:window.vaultTest.count}, (_, i) => ({
          ...source.entries[0], id:String(i), name:'Site ' + i, username:'person-' + i,
          email:'contact-' + i + '@example.test', aliases:['alias-' + i],
          urls:['site-' + i + '.test'], phone:'+1 202 555 ' + String(i).padStart(4, '0'),
          updatedAt:new Date(Date.UTC(2026, 0, 1, 0, i)).toISOString(),
        }))
        if (entries.length >= 10) {
          for (const i of [0, 1, 2]) {
            Object.assign(entries[i], {name:'', username:'', email:'', aliases:[], urls:[], phone:'',
              hasPassword:i===0, keyLabels:i===1 ? ['API'] : [], backupCount:i===2 ? 2 : 0,
              hasTotp:false, hasSensitiveNote:false})
          }
          for (const i of [5, 6]) Object.assign(entries[i], {name:'GitHub', username:'same'})
          entries.at(-1).loginLinks = [{provider:'GitHub', accountId:'6'}]
        }
        state = {...source, entries, layout:{...source.layout, allIds:entries.map(a => a.id)}}
      } else if (r?.op === 'favorite') {
        const ids = state.layout.favoriteIds
        state.layout.favoriteIds = r.enabled ? [...ids,r.id] : ids.filter(id => id !== r.id)
      } else if (r?.op === 'sort') {
        state.layout[r.view + 'Mode'] = r.mode
      } else if (r?.op === 'order') {
        state.layout[r.view === 'all' ? 'allIds' : 'favoriteIds'] = r.ids
      } else if (r?.op === 'openWebsite') {
        throw 'BROWSER'
      } else if (r?.op === 'reveal' && ['all','backupCodes'].includes(r.field)) {
        return {...await original(cmd, args), usedBackups:[1]}
      } else {
        const result = await original(cmd, args)
        if (r?.op !== 'save') return result
      }
      return structuredClone(state)
    }
  })

  for (const n of [0, 1, 10, 50, 200]) {
    await page.evaluate(n => {window.vaultTest.count = n}, n)
    await master.fill('fixture-only')
    await button('解锁').click()
    await search.waitFor()
    assert.equal(await search.inputValue(), '')
    assert.equal(await rows.count(), n)
    if (!n) {
      await button('新增账号').waitFor()
      await button('导入文件').waitFor()
      assert.equal(await page.locator('.moves button').count(), 0)
    } else {
      assert(await rows.first().locator('.moves button').first().isDisabled())
      assert(await rows.last().locator('.moves button').last().isDisabled())
      await search.fill('contact-' + (n-1) + '@')
      assert.equal(await rows.count(), 1)
      assert.equal(await page.locator('.moves button:enabled').count(), 0)
    }
    if (n !== 200) await button('锁定密码本').click()
  }
  await search.clear()
  await page.setViewportSize({width:1080, height:600})
  const pane = page.locator('.detail-pane')
  const selectRow = i => rows.nth(i).locator('.select-entry').click()
  const scrollDetails = async () => {
    await pane.evaluate(el => el.scrollTo(0, el.scrollHeight))
    assert(await pane.evaluate(el => el.scrollTop > 100))
  }
  const expectTop = async name => {
    await pane.getByRole('heading', {name, exact:true}).waitFor()
    assert.equal(await pane.evaluate(el => el.scrollTop), 0)
  }
  await selectRow(9)
  await scrollDetails()
  await page.locator('.language-switch').click()
  assert(await pane.evaluate(el => el.scrollTop > 100))
  await page.locator('.language-switch').click()
  await selectRow(10)
  await expectTop('Site 10')
  await scrollDetails()
  await search.fill('contact-9@')
  await expectTop('Site 9')
  await scrollDetails()
  await search.clear()
  await expectTop('Site 10')
  await page.setViewportSize({width:360, height:720})
  await button('返回列表').click()
  await rows.nth(10).locator('.select-entry[aria-current=true]').waitFor()
  console.log('PASS new desktop details start at the top, same account retains scroll and mobile returns to its row')
  assert.deepEqual((await rows.locator('.select-entry span').allTextContents()).slice(0,3),
    ['密码', '密钥', '备用码 · 2 个'])
  for (const term of ['site 199', 'ALIAS-199', 'site-199.test', 'PERSON-199', 'contact-199@', '+1 202 555 0199']) {
    await search.fill(term)
    assert.equal(await rows.count(), 1)
    assert.equal(await rows.locator('strong').innerText(), 'Site 199')
  }
  await search.fill('github')
  assert.equal(await rows.count(), 2)
  assert.equal(await page.locator('.moves button:enabled').count(), 0)
  for (const [i, email] of ['contact-5@', 'contact-6@'].entries()) {
    assert((await rows.nth(i).innerText()).includes(email))
    const star = rows.nth(i).locator('.star')
    assert(await star.evaluate((el, expected) =>
      document.getElementById(el.getAttribute('aria-describedby'))?.textContent.includes(expected), email))
    await star.click()
    await rows.nth(i).locator('.star[aria-pressed=true]').waitFor()
  }
  await search.clear()
  await page.locator('nav button').last().click()
  await rows.first().locator('.moves button').last().click()
  await rows.first().filter({hasText:'contact-6@'}).waitFor()
  assert.match(await rows.first().innerText(), /contact-6@/)
  await sortBy('nameAsc')
  assert.equal(await page.locator('.moves').count(), 0)
  await page.locator('nav button').first().click()
  assert.equal(await mode.inputValue(), 'manual')
  assert.match(await rows.nth(5).innerText(), /contact-5@/)
  await sortBy('updatedDesc')
  assert.equal(await rows.first().locator('strong').innerText(), 'Site 199')
  await page.locator('nav button').last().click()
  assert.equal(await mode.inputValue(), 'nameAsc')
  await sortBy('manual')
  await rows.first().filter({hasText:'contact-6@'}).waitFor()
  assert.match(await rows.first().innerText(), /contact-6@/)
  await page.locator('nav button').first().click()
  assert.equal(await mode.inputValue(), 'updatedDesc')
  await sortBy('manual')
  console.log('PASS 0/1/10/50/200 account lists, credential-only hints, search, favorites and independent sort modes')

  async function selectedVisible() {
    await page.waitForFunction(() => {
      const selected = document.querySelector('.select-entry[aria-current=true]')?.getBoundingClientRect()
      const list = document.querySelector('.account-list').getBoundingClientRect()
      return selected && selected.top >= list.top && selected.bottom <= list.bottom
    })
  }
  await search.fill('contact-199@')
  await rows.first().locator('.select-entry').click()
  await button('返回列表').click()
  assert.equal(await search.inputValue(), 'contact-199@')
  await search.clear()
  await selectedVisible()
  await sortBy('updatedDesc')
  await selectedVisible()
  await sortBy('manual')
  await selectedVisible()
  console.log('PASS selected account remains visible after clearing search and switching sort orders')
  await rows.last().locator('.select-entry').click()
  const linked = page.locator('.relations button')
  assert.match(await linked.innerText(), /contact-6@/)
  await linked.click()
  await button('返回列表').click()
  const active = page.locator('.select-entry[aria-current=true]')
  assert.match(await active.innerText(), /contact-6@/)
  await selectedVisible()
  await active.click()
  await linked.click()
  await page.getByRole('heading', {name:'Site 199'}).waitFor()
  await page.locator('.account .inline-link').first().click()
  await page.getByText(/无法打开网址/).waitFor()
  await page.locator('.language-switch').click()
  await page.getByText(/Could not open the website/).waitFor()
  await button('Copy Website').click()
  assert.deepEqual(await page.evaluate(() => window.vaultTest.copied), ['199','url:0'])
  console.log('PASS same-name linked identity, back to selected row and localized browser error with copy still available')

  const used = page.locator('.backup-list .used-code')
  assert.equal(await used.count(), 0)
  await button('Show Backup codes · 2').click()
  await master.fill('fixture-only')
  await button('Verify and show').click()
  assert.equal(await used.innerText(), 'Used')
  assert.deepEqual(await page.locator('.backup-list .revealed').allTextContents(), ['0001','0002'])
  assert.equal(await page.locator('.backup-list li').nth(1).locator('.used-code').count(), 1)
  for (const i of [0,1]) {
    await button('Copy backup code ' + (i+1)).click()
    assert.deepEqual(await page.evaluate(() => window.vaultTest.copied), ['199','backup:' + i,'view-backupCodes'])
    assert.equal(await used.count(), 1)
  }
  await page.locator('.language-switch').click()
  assert.equal(await used.innerText(), '已使用')
  await page.evaluate(() => window.dispatchEvent(new Event('blur')))
  await used.waitFor({state:'detached'})
  assert.equal(await page.locator('.backup-list .revealed').count(), 0)
  await page.evaluate(() => window.dispatchEvent(new Event('focus')))
  await page.locator('.language-switch').click()
  await button('Edit').click()
  await button('Manage backup codes').click()
  assert.equal(await used.count(), 0)
  await page.locator('[name=previewMaster]').fill('fixture-only')
  await button('Show codes').click()
  assert.equal(await used.innerText(), 'Used')
  await button('Delete backup code 2').click()
  await button('Save account').click()
  await master.fill('discard-this-verification')
  await button('Undo deletion of backup code 2').click()
  assert.equal(await master.count(), 0)
  await button('Replace all').click()
  await dialog.locator('[name=backupCodes]').fill('0123')
  await button('Cancel replacement').click()
  await button('Save account').click()
  await dialog.waitFor({state:'detached'})
  const unchanged = await page.evaluate(() => window.vaultTest.saved)
  assert.deepEqual(unchanged.removeBackups, [])
  assert.deepEqual(unchanged.backupCodes, [])
  console.log('PASS backup usage follows the grant, per-code copying, undo after verification prompt and cancelled replacement')

  // A warning must actually be readable, even under the sticky dialog header.
  async function readable(pattern) {
    const note = dialog.getByText(pattern)
    await note.evaluate(node => node.scrollIntoView({block:'center'}))
    assert(await note.evaluate(node => {
      const r = node.getBoundingClientRect()
      return node.contains(document.elementFromPoint(r.x+r.width/2, r.y+r.height/2)) &&
        node.scrollWidth <= node.clientWidth + 1
    }), 'Hidden warning ' + pattern)
    assert(await dialog.evaluate(node => node.scrollWidth <= node.clientWidth + 1))
  }
  for (const en of [true,false]) {
    const choose = (english,chinese) => en ? english : chinese
    const click = (english,chinese) => button(choose(english,chinese)).click()
    const cancel = () => click('Cancel','取消')
    await page.setViewportSize({width:en ? 320 : 360,height:640})
    await click('Edit','编辑')
    await dialog.locator('textarea[name=password]').fill('discarded replacement')
    await click('Remove saved Password','移除已保存的密码')
    await click('Save account','保存账号')
    await readable(choose(/Remove on save/,/保存后移除以下内容/))
    await master.fill('fixture-only')
    await master.press('Enter')
    await dialog.waitFor({state:'detached'})
    const saved = await page.evaluate(() => window.vaultTest.saved)
    assert.equal(saved.password,'')
    assert.deepEqual(saved.clear,['password'])
    await click('Edit','编辑')
    await click('Manage backup codes','管理备用码')
    for (const i of [1,2]) await click('Delete backup code ' + i, '删除第 ' + i + ' 条备用码')
    await readable(choose(/Saving will delete all/,/保存后将清空全部/))
    await click('Save account','保存账号')
    await readable(choose(/master password to delete all/,/确认清空全部/))
    await cancel()
    await click('Edit','编辑')
    await click('Replace all','整组替换')
    await dialog.locator('[name=backupCodes]').fill('   \n  ')
    await click('Save account','保存账号')
    await readable(choose(/Enter new backup codes/,/请填写新备用码/))
    await cancel()
    await click('Export account','导出本条')
    await dialog.locator('select').selectOption('json')
    await readable(choose(/Anyone with this file/,/任何拿到文件的人/))
    await dialog.locator('.actions .primary').click({trial:true})
    await cancel()
    await page.evaluate(() => {
      window.vaultTest.importResult = {token:'test',mapping:null,total:1,added:0,
        issues:[{row:1,reason:'conflict',target:'6',earlier:null}]}
    })
    await click('Import accounts','导入账号')
    await click('Choose file and import','选择文件并导入')
    await readable(choose(/Conflicts are skipped/,/冲突默认跳过/))
    // Both GitHub entries have the same name and username. Match the target ID.
    const conflict = dialog.locator('[data-row="1"][data-reason="conflict"]')
    const target = await conflict.locator('small').innerText()
    assert.match(target, /contact-6@example\.test/)
    assert.doesNotMatch(target, /contact-5@example\.test/)
    assert.equal(await conflict.getByRole('checkbox').isChecked(), false)
    await dialog.locator('button[data-review]').click({trial:true})
    await cancel()
    await click('Backup and restore','整库备份与恢复')
    await click('Restore from a snapshot','从快照恢复整库')
    for (const pass of ['current-master','original-master']) {
      await master.fill(pass)
      await dialog.locator('.actions .primary').click()
    }
    await readable(choose(/replace your entire vault/,/整体替换当前密码本/))
    const confirm = dialog.locator('.destructive')
    assert(await confirm.isDisabled())
    await dialog.getByRole('checkbox').check()
    await confirm.click({trial:true})
    await cancel()
    if (en) await page.locator('.language-switch').click()
  }
  console.log('PASS bilingual removal, backup-code clearing and replacement, plaintext export, conflict and restore warnings')
}

import assert from 'node:assert/strict'

// UI coverage only. The matching end-to-end selection and file contents
// are checked by the Rust migration suite with the real SQLite store.
export async function testTransfer(page) {
  const dialog = page.locator('dialog')
  const master = page.locator('[name=master]')
  const submit = dialog.locator('.primary')
  const checkboxes = dialog.locator('.scope-list input')
  const button = name => page.getByRole('button', {name, exact: true})
  const fit = async () => {
    assert(await dialog.evaluate(node => node.scrollWidth <= node.clientWidth + 1))
    await submit.click({trial:true})
  }
  for (const en of [false, true]) {
    await page.setViewportSize({width: en ? 320 : 360, height: 660})
    await page.goto('http://tauri.localhost/')
    await master.waitFor()
    if ((await page.locator('html').getAttribute('lang') === 'en') !== en) {
      await page.locator('.language-switch').click()
    }
    await page.evaluate(() => {
      const bridge = window.__TAURI_INTERNALS__
      const invoke = bridge.invoke
      bridge.invoke = async (cmd, args) => {
        const r = args.request
        if (r?.op === 'unlock') {
          const state = await invoke(cmd, args)
          const entries = state.entries.slice(0,4).map((a,i)=>({
            ...a, name:['Group A','Group B','Group C','Unselected D'][i],
            hasPassword:i!==1, urls:i===2 ? [] : ['a.example.test','b.example.test'],
          }))
          return {...state, entries, layout:{...state.layout,allIds:entries.map(a=>a.id)}}
        }
        if (r?.op === 'exportFile' && r.master !== 'fixture-only') throw 'AUTH'
        if (r?.op === 'importFile') return {token:'map',total:6,mapping:['name','username','username',''],issues:[],added:0}
        if (r?.op === 'confirmImport') {
          window.vaultTest.decision = r
          return {token:'review',total:6,mapping:null,added:2,issues:[
            {row:3,reason:'duplicate',earlier:2}, {row:4,reason:'conflict',target:'0'},
            {row:5,reason:'invalid'}, {row:6,reason:'sameId',target:'1'},
          ]}
        }
        return invoke(cmd,args)
      }
    })
    await master.fill('fixture-only')
    await button(en?'Unlock':'解锁').click()
    await button(en?'Export all accounts':'导出全部账号').click()
    await dialog.locator('summary').click()
    await button(en?'Clear selection':'清空选择').click()
    const filter = dialog.locator('input[type=search]')
    await filter.fill('group')
    await button(en?'Select matches':'选中搜索结果').click()
    await dialog.locator('select').selectOption('csv')
    await dialog.getByText(en?/1 to export, 2 skipped/:/可导出 1 条，跳过 2 条/).waitFor()
    await dialog.getByText(en?/Anyone with this file/:/任何拿到文件的人/).waitFor()
    await fit()
    await master.fill('fixture-only')
    await filter.fill('Group A')
    await button(en?'Clear matches':'取消选中搜索结果').click()
    assert.equal(await master.inputValue(),'')
    assert(await submit.isDisabled())
    await filter.clear()
    assert.deepEqual(await checkboxes.evaluateAll(nodes=>nodes.map(n=>n.checked)),[false,true,true,false])
    await checkboxes.first().check()
    await master.fill('fixture-only')
    await dialog.locator('select').selectOption('json')
    assert.equal(await master.inputValue(),'')
    await dialog.locator('select').selectOption('csv')
    await master.fill('wrong-password')
    await submit.click()
    await dialog.getByRole('alert').waitFor()
    assert.equal(await page.evaluate(()=>!!window.vaultTest.exported),false)
    await master.fill('fixture-only')
    await submit.click()
    await dialog.waitFor({state:'detached'})
    assert.deepEqual(await page.evaluate(()=>window.vaultTest.exported.ids.sort()),['0','1','2'])
    await button(en?'Import accounts':'导入账号').click()
    await submit.click()
    const columns = dialog.locator('select')
    await dialog.getByText(en?/mapped only once/:/同一字段只能选一次/).waitFor()
    assert(await submit.isDisabled())
    await columns.nth(2).selectOption('')
    await columns.nth(1).selectOption('')
    await dialog.getByText(en?/Map at least one/:/请至少指定用户名/).waitFor()
    assert(await submit.isDisabled())
    await columns.nth(2).selectOption('password')
    await submit.click()
    await dialog.getByText(en?/Duplicates in file: 1 · Conflicts: 2 · Invalid: 1/:/批内重复 1 条，冲突 2 条，无效 1 条/).waitFor()
    assert.deepEqual(await page.evaluate(()=>window.vaultTest.decision.mapping),['name','','password',''])
    assert.equal(await checkboxes.count(),2)
    await checkboxes.first().check()
    await dialog.getByText(en?/3 to add, 3 to skip/:/预计新增 3 条，跳过 3 条/).waitFor()
    await fit()
    await button(en?'Cancel':'取消').click()
    await dialog.waitFor({state:'detached'})
    console.log('PASS ' + (en?'English':'Chinese') + ' CSV scope, authorization reset, mapping and conflict counts')
  }
}

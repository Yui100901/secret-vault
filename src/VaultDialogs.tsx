import { useRef, useState } from 'react'
import { ArrowDownToLine, ArrowUpFromLine, FileLock2, Plus, X } from 'lucide-react'
import { api, type Account, type Draft, type Format, type State } from './api'
import { accountName, MasterInput, Modal, Notice, takeValue, useAction } from './ui'

import { LoginEditor, identity } from './LoginLinks'
import { useDisclosure } from './useDisclosure'

type BaseProps = {
  cancel: () => void
  commit: (state: State, message: string, select?: string) => void
}

export function ChangeMaster({ cancel, lock }: { cancel: () => void; lock: () => void }) {
  const { busy, error, run } = useAction()
  return <Modal title="修改主密码" onClose={cancel} busy={busy}>
    <form className="dialog-body stack" autoComplete="off" onSubmit={e => {
      e.preventDefault()
      const form = e.currentTarget
      const master = takeValue(form, 'master')
      const password = takeValue(form, 'password')
      const repeat = takeValue(form, 'repeat')
      void run(async () => {
        if (Array.from(password).length < 8) throw new Error('新主密码至少需要 8 个字符。')
        if (password !== repeat) throw new Error('两次输入的新主密码不一致。')
        await api.changeMaster(master, password)
        lock()
      })
    }}>
      <p className="muted">修改后将自动锁定，请用新主密码重新解锁。之前导出的迁移文件不受影响。</p>
      <MasterInput initial label="当前主密码" />
      <MasterInput first name="password" label="新主密码" />
      <MasterInput first name="repeat" label="确认新主密码" />
      <Notice message={error} />
      <div className="actions">
        <button type="button" onClick={cancel} disabled={busy}>取消</button>
        <button className="primary" disabled={busy}>{busy ? '修改中…' : '修改并锁定'}</button>
      </div>
    </form>
  </Modal>
}

function lines(value: string): string[] {
  return value.split(/\r?\n/).map(v => v.trim()).filter(Boolean)
}

function makeDraft(form: HTMLFormElement, keyIds: number[]): Draft {
  const data = new FormData(form)
  const get = (key: string) => String(data.get(key) ?? '')
  const keys = keyIds.map(id => ({
    label: get('keyLabel' + id).trim(),
    value: get('keyValue' + id),
  })).filter(k => k.label || k.value)
  if (keys.some(k => !k.label || !k.value)) throw new Error('请为每个密钥填写名称和值。')
  return {
    loginLinks: [], removeBackups: [],
    name: get('name').trim(),
    aliases: lines(get('aliases')),
    urls: lines(get('urls')),
    username: get('username'),
    email: get('email').trim(),
    phone: get('phone').trim(),
    note: get('note'),
    password: get('password'),
    keys,
    totp: get('totp').trim(),
    backupCodes: lines(get('backupCodes')),
    sensitiveNote: get('sensitiveNote'),
  }
}

export function EditAccount({ account, accounts, cancel, commit }: BaseProps & { account?: Account; accounts: Account[] }) {
  const [links, setLinks] = useState(account?.loginLinks ?? [])
  const [removed, setRemoved] = useState<number[]>([])
  const [replace, setReplace] = useState(!account?.backupCount)
  const [manage, setManage] = useState(false)
  const preview = useDisclosure()
  const count = account?.backupCount ?? 0
  const clearing = count > 0 && removed.length === count
  async function showCodes(form:HTMLFormElement) {
    if (!account) return
    const request = preview.generation.current
    const result = await api.reveal(account.id,'backupCodes',takeValue(form,'previewMaster'))
    preview.show('backupCodes',result,request)
  }
  const { busy, error, run } = useAction()
  const next = useRef(0)
  const [keys, setKeys] = useState<number[]>([])
  const [confirm, setConfirm] = useState(false)
  const edit = !!account
  const changes = (draft: Draft) => !!account && !!(
    draft.removeBackups.length || (account.hasPassword && draft.password) || (account.hasTotp && draft.totp) ||
    (account.hasSensitiveNote && draft.sensitiveNote) || (account.backupCount && draft.backupCodes.length) ||
    (account.keyLabels.length && draft.keys.length)
  )
  return <Modal title={edit ? '编辑账号' : '新增账号'} large onClose={cancel} busy={busy}>
    <form className="stack dialog-body" autoComplete="off" autoCapitalize="none" autoCorrect="off" spellCheck={false}
      onSubmit={e => {
        e.preventDefault()
        const form = e.currentTarget
        void run(async () => {
          const master = takeValue(form, 'master')
          const draft = makeDraft(form, keys)
          draft.loginLinks = links.map(l => ({...l, provider:l.provider.trim()}))
          const seen = new Set<string>()
          for (const link of draft.loginLinks) {
            if (!link.provider) throw new Error('请填写登录提供方。')
            const key = JSON.stringify([link.provider.toLowerCase(), link.accountId])
            if (seen.has(key)) throw new Error('登录方式重复，请检查提供方和关联账号。')
            seen.add(key)
          }
          if (replace && count && !draft.backupCodes.length) throw new Error('请填写新备用码，或取消整组替换。')
          draft.removeBackups = removed
          preview.clear()
          if (changes(draft) && !master) {
            setConfirm(true)
            window.requestAnimationFrame(() => form.querySelector<HTMLInputElement>('[name=master]')?.focus())
            return
          }
          const state = await api.save(draft, account?.id, master || undefined)
          commit(state, edit ? '已更新账号' : '已添加账号', account?.id)
        })
      }}>
      <label>账号名称<input name="name" data-initial="" placeholder="网站或应用名称（选填）" defaultValue={account?.name} /></label>
      <div className="form-pair">
        <label>用户名<input name="username" defaultValue={account?.username} /></label>
        <label>{account?.hasPassword ? '替换密码' : '密码'}<input type="password" data-sensitive="" name="password"
          autoComplete="off" placeholder={account?.hasPassword ? '留空保留原密码' : '输入登录密码'} /></label>
      </div>
      <div className="form-pair">
        <label>邮箱<input name="email" inputMode="email" defaultValue={account?.email} /></label>
        <label>电话<input name="phone" inputMode="tel" defaultValue={account?.phone} /></label>
      </div>
      <div className="form-pair">
        <label>网址<textarea name="urls" rows={2} placeholder="每行一个网址" defaultValue={account?.urls.join('\n')} /></label>
        <label>别名<textarea name="aliases" rows={2} placeholder="每行一个别名" defaultValue={account?.aliases.join('\n')} /></label>
      </div>
      <LoginEditor links={links} accounts={accounts.filter(a => a.id !== account?.id)} change={setLinks}/>
      <label>普通备注<textarea name="note" rows={2} placeholder="解锁后可直接查看" defaultValue={account?.note} /></label>
      <hr />
      <div>
        <h3>密钥与敏感内容</h3>
        <p className="muted">{edit
          ? '留空即可保留原内容。填写密钥或备用码将替换对应的整组内容。'
          : '按需填写。查看原文需要再次验证主密码。'}</p>
      </div>
      <div className="stack">
        {account && account.keyLabels.length > 0 && <p className="muted">现有密钥 · {account.keyLabels.join('、')}</p>}
        {keys.map((k, i) => <div className="row key-row" key={k}>
          <label>密钥 {i + 1}<input name={'keyLabel' + k} placeholder="密钥名称" /></label>
          <label>密钥值<input name={'keyValue' + k} type="password" autoComplete="off" data-sensitive="" /></label>
          <button type="button" className="icon" aria-label={'移除新密钥 ' + (i + 1)}
            onClick={() => setKeys(current => current.filter(id => id !== k))}><X size={16}/></button>
        </div>)}
        <button type="button" className="add-key" onClick={() => {
          const id = next.current++
          setKeys(current => [...current, id])
        }}><Plus size={16} />添加普通密钥</button>
      </div>
      <label>TOTP 原始密钥
        <input type="password" name="totp" data-sensitive="" autoComplete="off"
          placeholder={account?.hasTotp ? '已设置，留空保留' : 'Base32 密钥或 otpauth:// 链接'} />
      </label>
      {count > 0 && <section className="stack backup-editor">
        <div className="row between">
          <h3>备用码 · {count} 个</h3>
          <button type="button" onClick={() => {
            preview.clear(); setRemoved([]); setManage(false); setReplace(!replace)
          }}>{replace ? '取消整组替换' : '整组替换'}</button>
        </div>
        {replace ? <p className="warning">保存后将覆盖全部旧备用码。</p> : <>
          <button type="button" onClick={() => {preview.clear(); setManage(!manage)}}>
            {manage ? '收起备用码' : '管理备用码'}{removed.length ? ' · 待删除 ' + removed.length + ' 个' : ''}
          </button>
          {manage && <>
            {preview.view ? <button type="button" onClick={preview.clear}>隐藏备用码 · {preview.seconds} 秒</button>
              : <div className="row">
                <input name="previewMaster" type="password" data-sensitive="" autoComplete="off" aria-label="查看备用码的主密码"
                  placeholder="输入主密码查看原文" onKeyDown={e => {
                    if (e.key === 'Enter') {
                      e.preventDefault()
                      const form = e.currentTarget.form!
                      void run(() => showCodes(form))
                    }
                  }}/>
                <button type="button" disabled={busy} onClick={e => {
                  const form = e.currentTarget.form!
                  void run(() => showCodes(form))
                }}>查看备用码</button>
              </div>}
            <ol className="backup-list">
              {Array.from({length:count},(_,i) => <li key={i} className={removed.includes(i) ? 'pending-delete' : ''}>
                <small>{i+1}</small>
                {preview.view ? <span className="revealed" data-secret-output={'backup:'+i}/> : <span className="mask">••••••••</span>}
                <button type="button" aria-label={(removed.includes(i) ? '撤销删除' : '删除')+'第 '+(i+1)+' 条备用码'}
                  onClick={() => setRemoved(r => r.includes(i) ? r.filter(n => n !== i) : [...r,i])}>
                  {removed.includes(i) ? '撤销' : '删除'}</button>
              </li>)}
            </ol>
          </>}
          {clearing && <p className="warning">保存后将清空全部备用码。可撤销删除或取消编辑。</p>}
        </>}
      </section>}
      {replace && <label>{count ? '新备用码' : '备用码'}<textarea name="backupCodes" data-sensitive="" rows={2}
        placeholder="每行一个备用码" /></label>}
      <label>敏感备注<textarea name="sensitiveNote" data-sensitive="" rows={2}
        placeholder={account?.hasSensitiveNote ? '已有敏感备注，留空保留' : '例如恢复问题的答案'} /></label>
      {confirm && <div className="stack callout"><p>{clearing ? '确认清空全部备用码，请验证主密码。' : '正在修改敏感内容，请验证主密码。'}</p><MasterInput /></div>}
      <Notice message={error} />
      <div className="actions">
        <button type="button" onClick={cancel} disabled={busy}>取消</button>
        <button className="primary" disabled={busy}>{busy ? '保存中…' : confirm ? '验证并保存' : '保存账号'}</button>
      </div>
    </form>
  </Modal>
}

export function RemoveAccount({ account, accounts, cancel, commit }: BaseProps & { account: Account; accounts: Account[] }) {
  const affected = accounts.filter(a => a.loginLinks.some(l => l.accountId === account.id))
  const { busy, error, run } = useAction()
  return <Modal title="删除账号" busy={busy} onClose={cancel}>
    <form className="dialog-body stack" autoComplete="off" onSubmit={e => {
      e.preventDefault()
      const master = takeValue(e.currentTarget, 'master')
      void run(async () => commit(await api.remove(account.id, master), '已删除账号'))
    }}>
      {!!affected.length && <p className="warning">以下账号将保留并显示「待关联」，不会撤销网站授权。{affected.map(identity).join('、')}</p>}
      <p>删除「{accountName(account)}」及其密码、密钥、备用码和备注？此操作无法撤销。</p>
      <MasterInput initial />
      <Notice message={error} />
      <div className="actions">
        <button type="button" onClick={cancel} disabled={busy}>取消</button>
        <button className="destructive" disabled={busy}>{busy ? '删除中…' : '确认删除'}</button>
      </div>
    </form>
  </Modal>
}

export function Transfer({ exporting, account, cancel, commit, done, picking }: BaseProps & {
  exporting: boolean
  account?: Account
  done: (message: string) => void
  picking: (open: boolean) => void
}) {
  const { busy, error, run } = useAction()
  const [format, setFormat] = useState<Format>('encrypted')
  const title = exporting ? account ? '导出当前账号' : '导出全部账号' : '导入账号'
  return <Modal title={title} busy={busy} onClose={cancel}>
    <form className="dialog-body stack" autoComplete="off" onSubmit={e => {
      e.preventDefault()
      const form = e.currentTarget
      const password = takeValue(form, 'filePassword')
      const confirmation = takeValue(form, 'repeat')
      const master = takeValue(form, 'master')
      void run(async () => {
        if (exporting && format === 'encrypted' && password !== confirmation) {
          throw new Error('两次输入的备份密码不一致。')
        }
        picking(true)
        try {
          if (exporting) {
            await api.exportFile(format, master, password || undefined, account ? [account.id] : undefined)
            done(format === 'encrypted' ? '已导出加密备份' : '已导出明文文件，请妥善保管')
          } else {
            const result = await api.importFile(password || undefined)
            commit(result.state, '导入完成，新增 ' + result.added + ' 条，跳过 ' + result.skipped + ' 条')
          }
        } finally {
          picking(false)
        }
      })
    }}>
      {exporting ? <>
        {account && <p>仅导出「{accountName(account)}」的资料。</p>}
        <label>文件格式
          <select value={format} onChange={e => setFormat(e.target.value as Format)} disabled={busy}>
            <option value="encrypted">加密备份 · .pvault</option>
            <option value="json">明文 JSON</option>
            <option value="csv">明文 CSV</option>
          </select>
        </label>
        {format === 'encrypted'
          ? <>
            <p className="muted">请设置独立的备份密码。恢复文件时需要输入此密码。</p>
            <MasterInput name="filePassword" label="备份密码" first />
            <MasterInput name="repeat" label="确认备份密码" first />
          </>
          : <p className="warning">
            {format === 'csv' && 'CSV 仅导出同时有网址和密码的账号，包含名称、首个网址、用户名、密码和普通备注。请勿用电子表格打开。'}
            任何拿到文件的人都能查看其中的明文信息。仅在迁移时使用，完成后请删除文件。
          </p>}
        <small>请选择新的文件名，已有文件不会被覆盖。</small>
        <MasterInput label="验证当前主密码" />
      </> : <>
        <div className="row"><FileLock2 size={20}/><strong>文件仅在本机处理</strong></div>
        <p>支持浏览器导出的 CSV、明文 JSON 和加密备份（.pvault）。</p>
        <label>备份密码（仅导入加密备份时填写）
          <input name="filePassword" data-sensitive="" type="password" autoComplete="off" placeholder="CSV 和明文 JSON 请留空" />
        </label>
        <p className="muted">CSV 中的备注会存入敏感备注。请在导入完成后核对账号，并删除不再需要的明文源文件。</p>
      </>}
      <Notice message={error} />
      <div className="actions">
        <button type="button" disabled={busy} onClick={cancel}>取消</button>
        <button className="primary" disabled={busy}>
          {exporting ? <ArrowDownToLine size={16}/> : <ArrowUpFromLine size={16}/>}
          {busy ? '处理中…' : exporting ? '验证并导出' : '选择文件并导入'}
        </button>
      </div>
    </form>
  </Modal>
}

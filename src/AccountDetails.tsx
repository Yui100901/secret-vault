import { useEffect, useLayoutEffect, useState } from 'react'
import {
  ArrowLeft, ExternalLink, Copy, Eye, EyeOff, FileDown, Fingerprint, LockKeyhole, Pencil, Star, Trash2,
} from 'lucide-react'
import { api, type Account, type Grant } from './api'
import { accountName, Avatar, MasterInput, Modal, Notice, takeValue, useAction } from './ui'

import { useDisclosure } from './useDisclosure'
import { LoginLinks } from './LoginLinks'

type Challenge = { field: string; label: string; action: 'copy' | 'reveal' }

function Totp({ id, notify }: { id: string; notify: (message: string) => void }) {
  const [current, setCurrent] = useState<{code: string; expiresAt: number} | null>(null)
  const [time, setTime] = useState(() => Math.floor(Date.now() / 1000))
  const [failed, setFailed] = useState(false)
  const { busy, run, error } = useAction()
  const [attempt, setAttempt] = useState(0)
  useEffect(() => {
    let live = true
    let timer: number
    let expiry = 0
    async function tick() {
      const now = Math.floor(Date.now() / 1000)
      setTime(now)
      if (now >= expiry) {
        setCurrent(null)
        try {
          const next = await api.totp(id)
          if (!live) return
          expiry = next.expiresAt
          setCurrent(next)
        } catch {
          if (live) setFailed(true)
          return
        }
      }
      if (live) timer = window.setTimeout(tick, 1000 - Date.now() % 1000)
    }
    void tick()
    return () => { live = false; window.clearTimeout(timer) }
  }, [id, attempt])
  const remaining = current ? Math.max(0, current.expiresAt - time) : 0
  return <>
    <div className="otp row between">
      <div>
        <div className="row otp-label"><Fingerprint size={16} />动态验证码</div>
        {failed ? <button className="ghost" onClick={() => { setFailed(false); setAttempt(n => n + 1) }}>
          获取失败，点击重试
        </button> : <div className="otp-line">
          <strong>{current && remaining ? current.code.replace(/^(\d{3,4})(\d{3,4})$/, '$1 $2') : '—'}</strong>
          {remaining > 0 && <span>{remaining} 秒</span>}
        </div>}
      </div>
      <button className="icon" aria-label="复制当前动态验证码" title="复制当前动态验证码"
        disabled={busy || !remaining} onClick={() => void run(async () => {
          await api.copyTotp(id)
          notify('已复制当前动态验证码')
        })}><Copy size={18} /></button>
    </div>
    <Notice message={error} />
  </>
}

function Verify({ challenge, id, cancel, verified }: {
  challenge: Challenge
  id: string
  cancel: () => void
  verified: (value?: Grant) => void
}) {
  const { busy, error, run } = useAction()
  const action = challenge.action === 'copy' ? '复制' : '查看'
  return <Modal title={action + challenge.label} onClose={cancel} busy={busy}>
    <form autoComplete="off" className="dialog-body stack" onSubmit={e => {
      e.preventDefault()
      const master = takeValue(e.currentTarget, 'master')
      void run(async () => {
        if (challenge.action === 'copy') {
          await api.copy(id, challenge.field, master)
          verified()
        } else {
          const result = await api.reveal(id, challenge.field, master)
          verified(result)
        }
      })
    }}>
      <p className="muted">{challenge.action === 'copy'
        ? '请再次输入主密码。验证后仅复制这一项。'
        : challenge.field === 'all' ? '仅显示当前账号的敏感内容，120 秒后自动隐藏。切换账号或离开详情时立即结束。'
        : '请再次输入主密码。仅显示这一项，15 秒后自动隐藏。'}</p>
      <MasterInput initial />
      <Notice message={error} />
      <div className="actions"><button type="button" disabled={busy} onClick={cancel}>取消</button>
        <button className="primary" disabled={busy}>{busy ? '验证中…' : '验证并' + action}</button>
      </div>
    </form>
  </Modal>
}

export function AccountDetails({ account, accounts, visit, favorite, onFavorite, onBack, edit, remove, exportOne, notify, disabled }: {
  account: Account
  accounts: Account[]
  visit: (id:string) => void
  favorite: boolean
  onFavorite: () => void
  onBack: () => void
  edit: () => void
  remove: () => void
  exportOne: () => void
  notify: (message: string) => void
  disabled: boolean
}) {
  const [challenge, setChallenge] = useState<Challenge | null>(null)
  const { view, seconds, clear, generation, show } = useDisclosure()
  const [focused, setFocused] = useState(true)
  const { busy, error, run } = useAction()
  const all = view?.field === 'all'
  const token = generation.current
  function abandon() { setChallenge(null); clear() }

  useEffect(() => {
    function blur() { setChallenge(null); setFocused(false) }
    function focus() { setFocused(true) }
    window.addEventListener('blur', blur)
    window.addEventListener('focus', focus)
    return () => {
      window.removeEventListener('blur', blur)
      window.removeEventListener('focus', focus)
    }
  }, [])
  useLayoutEffect(() => {
    if (!view) return
    function back(event: Event) {
      event.preventDefault()
      clear()
    }
    document.addEventListener('vault-back', back)
    return () => document.removeEventListener('vault-back', back)
  }, [view, clear])

  function copyShown(field:string, label:string) {
    if (!view) return
    void run(async () => {
      try {
        await api.copyVisible(account.id,field,view.token)
        notify('已复制' + label)
      } catch (err) {
        if (token === generation.current) clear()
        throw err
      }
    })
  }
  function plain(field: string, label: string, value: string) {
    const website = field.startsWith('url:')
    return value && <div className="entry-field" key={field}>
      <div className="field-body"><span>{label}</span>{website
        ? <button className="inline-link" aria-label={'打开' + label + ' ' + value} disabled={busy || disabled}
            onClick={() => void run(() => api.openWebsite(account.id, Number(field.slice(4))))}>
            <span dir="ltr">{value}</span><ExternalLink size={14}/></button>
        : <div dir="auto">{value}</div>}</div>
      <button className="icon" title={'复制' + label} aria-label={'复制' + label} disabled={busy || disabled}
        onClick={() => void run(async () => {
          await api.copy(account.id, field, '')
          notify('已复制' + label)
        })}><Copy size={16} /></button>
    </div>
  }
  function secret(field: string, label: string) {
    const showing = all || view?.field === field
    function ask(action: Challenge['action']) {
      if (showing && action === 'copy') { copyShown(field,label); return }
      abandon()
      if (!showing) setChallenge({field,label,action})
    }
    const codes = field === 'backupCodes'
    return <div key={field} className="secret-block">
      <div className="entry-field">
        <div className="field-body">
          <span className="row"><LockKeyhole size={12} />{label}</span>
          {showing ? !codes && <div className="revealed" dir="auto" data-secret-output={field}/>
            : <div className="mask" aria-label="已隐藏">••••••••••</div>}
        </div>
        {!all && <button className="icon" disabled={disabled} onClick={() => ask('reveal')}
          title={showing ? '立即隐藏' : '验证主密码后查看'} aria-label={(showing ? '隐藏' : '查看') + label}>
          {showing ? <EyeOff size={17} /> : <Eye size={17} />}
        </button>}
        <button className="icon" disabled={disabled || busy} onClick={() => ask('copy')}
          title={showing ? '复制' : '验证主密码后复制'} aria-label={'复制' + label}><Copy size={16} /></button>
      </div>
      {codes && showing && <ol className="backup-list">
        {Array.from({length: account.backupCount}, (_, i) =>
          <li key={i}><span className="revealed" data-secret-output={'backup:'+i}/>
            <button className="icon" disabled={busy || disabled} aria-label={'复制第 '+(i+1)+' 条备用码'}
              onClick={() => copyShown('backup:'+i,'备用码')}><Copy size={16}/></button>
          </li>)}
      </ol>}
    </div>
  }
  const hasSecrets = account.hasPassword || account.hasTotp || account.keyLabels.length > 0
    || account.backupCount > 0 || account.hasSensitiveNote || account.sensitiveFields.length > 0
  const countdown = [Math.floor(seconds / 60), seconds % 60].map(n => String(n).padStart(2,'0')).join(':')
  return <article className="account">
    <button className="ghost back" onClick={onBack}><ArrowLeft size={16} />返回列表</button>
    <div className="detail-head">
      <div className="row identity">
        <Avatar name={accountName(account)} />
        <div>
          <h1>{accountName(account)}</h1>
          {account.aliases.length > 0 && <p className="muted">别名 · {account.aliases.join('、')}</p>}
        </div>
      </div>
      <div className="row tools">
        <button className={'icon star' + (favorite ? ' marked' : '')} aria-pressed={favorite}
          title={favorite ? '取消收藏' : '加入收藏'} aria-label={favorite ? '取消收藏' : '加入收藏'}
          onClick={onFavorite} disabled={disabled}><Star size={18} fill={favorite ? 'currentColor' : 'none'} /></button>
        {hasSecrets && !all && <button disabled={disabled || busy} onClick={() => {
          abandon()
          setChallenge({field:'all',label:'全部敏感内容',action:'reveal'})
        }}><Eye size={15}/>显示全部</button>}
        <button onClick={() => { abandon(); edit() }} disabled={disabled}><Pencil size={15} />编辑</button>
      </div>
    </div>
    {all && <div className="row between exposure"><span>仅当前账号 · 剩余 {countdown}</span>
      <button onClick={abandon}><EyeOff size={16}/>立即隐藏</button></div>}
    <Notice message={error} />
    <section className="group">
      {plain('username', '用户名', account.username)}
      {account.hasPassword && secret('password', '密码')}
      {account.hasTotp && focused && <Totp id={account.id} notify={notify} />}
      {account.urls.map((url, index) => plain('url:' + index, '网址' + (account.urls.length > 1 ? ' ' + (index + 1) : ''), url))}
      {plain('email', '邮箱', account.email)}
      {plain('phone', '电话', account.phone)}
    </section>
    <LoginLinks account={account} accounts={accounts} visit={visit}/>
    {account.sensitiveFields.length > 0 && <section className="group">
      {account.sensitiveFields.map(([i,label]) => secret('field:'+i,label))}
    </section>}
    {(account.keyLabels.length > 0 || account.hasTotp || account.backupCount > 0) &&
      <section><h3 className="group-title">密钥与恢复</h3>
        <div className="group">
          {account.keyLabels.map((label, i) => secret('key:' + i, label || '密钥 ' + (i + 1)))}
          {account.hasTotp && secret('totp', 'TOTP 原始密钥')}
          {account.backupCount > 0 && secret('backupCodes', '备用码 · ' + account.backupCount + ' 个')}
        </div>
      </section>}
    {(account.note || account.hasSensitiveNote) && <section>
      <h3 className="group-title">备注</h3>
      <div className="group">
        {account.note && <p className="note" dir="auto">{account.note}</p>}
        {account.hasSensitiveNote && secret('sensitiveNote', '敏感备注')}
      </div>
    </section>}
    {hasSecrets && <p className="security-note"><LockKeyhole size={13} />{view ? '已显示的内容可直接复制，复制不会延长时间。' : '查看或复制隐藏内容需要验证主密码。'}</p>}
    <footer className="detail-footer">
      <small>更新于 {new Date(account.updatedAt).toLocaleString('zh-CN', { dateStyle: 'medium', timeStyle: 'short' })}</small>
      <div className="row">
        <button className="ghost" disabled={disabled} onClick={() => { abandon(); exportOne() }}>
          <FileDown size={16}/>导出本条</button>
        <button className="ghost danger" disabled={disabled} onClick={() => { abandon(); remove() }}>
          <Trash2 size={16}/>删除</button>
      </div>
    </footer>
    {challenge && <Verify id={account.id} challenge={challenge} cancel={abandon} verified={value => {
      if (token !== generation.current || document.hidden) return
      setChallenge(null)
      if (value === undefined) notify('已复制' + challenge.label)
      else show(challenge.field, value, token)
    }} />}
  </article>
}

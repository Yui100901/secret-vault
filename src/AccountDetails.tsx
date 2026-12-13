import { useEffect, useLayoutEffect, useRef, useState } from 'react'
import {
  ArrowLeft, Copy, Eye, EyeOff, FileDown, Fingerprint, LockKeyhole, Pencil, Star, Trash2,
} from 'lucide-react'
import { api, type Account } from './api'
import { accountName, Avatar, MasterInput, Modal, Notice, takeValue, useAction } from './ui'

type Challenge = { field: string; label: string; action: 'copy' | 'reveal' }
type Visible = { field: string; expires: number }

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
  verified: (value?: string) => void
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
        : '请再次输入主密码。仅显示这一项，15 秒后自动隐藏。'}</p>
      <MasterInput initial />
      <Notice message={error} />
      <div className="actions"><button type="button" disabled={busy} onClick={cancel}>取消</button>
        <button className="primary" disabled={busy}>{busy ? '验证中…' : '验证并' + action}</button>
      </div>
    </form>
  </Modal>
}

export function AccountDetails({ account, favorite, onFavorite, onBack, edit, remove, exportOne, notify, disabled }: {
  account: Account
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
  const [visible, setVisible] = useState<Visible | null>(null)
  const [focused, setFocused] = useState(true)
  const generation = useRef(0)
  const transient = useRef('')
  const output = useRef<HTMLDivElement>(null)
  const { busy, error, run } = useAction()

  useEffect(() => {
    function hide() {
      generation.current++
      transient.current = ''
      setChallenge(null)
      setVisible(null)
      setFocused(false)
    }
    function focus() { setFocused(true) }
    window.addEventListener('blur', hide)
    window.addEventListener('focus', focus)
    return () => {
      generation.current++
      transient.current = ''
      window.removeEventListener('blur', hide)
      window.removeEventListener('focus', focus)
    }
  }, [])
  useEffect(() => {
    if (!visible) return
    function back(event: Event) {
      // First Back conceals the current field. The next one leaves the detail view.
      event.preventDefault()
      setVisible(null)
    }
    window.addEventListener('vault-back', back, true)
    return () => window.removeEventListener('vault-back', back, true)
  }, [visible])
  // Keep the value out of React state, props and their previous render snapshots.
  // Only a transient IPC response and this one text node need the revealed value.
  useLayoutEffect(() => {
    const node = output.current
    if (!visible || !node) return
    node.textContent = transient.current
    transient.current = ''
    const timer = window.setTimeout(() => setVisible(null), Math.max(0, visible.expires - Date.now()))
    return () => {
      node.textContent = ''
      window.clearTimeout(timer)
    }
  }, [visible])

  function plain(field: string, label: string, value: string) {
    return value && <div className="entry-field" key={field}>
      <div className="field-body"><span>{label}</span><div dir="auto">{value}</div></div>
      <button className="icon" title={'复制' + label} aria-label={'复制' + label} disabled={busy || disabled}
        onClick={() => void run(async () => {
          await api.copy(account.id, field, '')
          notify('已复制' + label)
        })}><Copy size={16} /></button>
    </div>
  }
  function secret(field: string, label: string) {
    const showing = visible?.field === field
    function ask(action: Challenge['action']) {
      generation.current++
      setVisible(null)
      if (showing && action === 'reveal') return
      setChallenge({ field, label, action })
    }
    return <div className="entry-field" key={field}>
      <div className="field-body">
        <span className="row"><LockKeyhole size={12} />{label}</span>
        {showing ? <div className="revealed" dir="auto" ref={output} />
          : <div className="mask" aria-label="已隐藏">••••••••••</div>}
      </div>
      <button className="icon" disabled={disabled} onClick={() => ask('reveal')}
        title={showing ? '立即隐藏' : '验证主密码后查看'} aria-label={(showing ? '隐藏' : '查看') + label}>
        {showing ? <EyeOff size={17} /> : <Eye size={17} />}
      </button>
      <button className="icon" disabled={disabled} onClick={() => ask('copy')}
        title="验证主密码后复制" aria-label={'复制' + label}><Copy size={16} /></button>
    </div>
  }
  const hasSecrets = account.hasPassword || account.hasTotp || account.keyLabels.length > 0
    || account.backupCount > 0 || account.hasSensitiveNote
  const token = generation.current
  const abandon = () => { generation.current++; setChallenge(null); setVisible(null) }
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
        <button onClick={() => { abandon(); edit() }} disabled={disabled}><Pencil size={15} />编辑</button>
      </div>
    </div>
    <Notice message={error} />
    <section className="group">
      {plain('username', '用户名', account.username)}
      {account.hasPassword && secret('password', '密码')}
      {account.hasTotp && focused && <Totp id={account.id} notify={notify} />}
      {account.urls.map((url, index) => plain('url:' + index, '网址' + (account.urls.length > 1 ? ' ' + (index + 1) : ''), url))}
      {plain('email', '邮箱', account.email)}
      {plain('phone', '电话', account.phone)}
    </section>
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
    {hasSecrets && <p className="security-note"><LockKeyhole size={13} />查看或复制带锁的内容，需要再次输入主密码。</p>}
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
      else {
        transient.current = value
        setVisible({ field: challenge.field, expires: Date.now() + 15000 })
      }
    }} />}
  </article>
}

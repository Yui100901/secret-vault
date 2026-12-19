import { useEffect, useLayoutEffect, useState } from 'react'
import {
  ArrowLeft, ExternalLink, Copy, Eye, EyeOff, FileDown, Fingerprint, LockKeyhole, Pencil, Star, Trash2,
} from 'lucide-react'
import { api, type Account, type Grant } from './api'
import { useLanguage } from './i18n'
import { accountName, Avatar, MasterInput, Modal, Notice, takeValue, useAction } from './ui'

import { useDisclosure } from './useDisclosure'
import { LoginLinks } from './LoginLinks'

type Challenge = { field: string; label: string; action: 'copy' | 'reveal' }

function Totp({ id, notify }: { id: string; notify: (message: string) => void }) {
  const { t } = useLanguage()
  const [current, setCurrent] = useState<{code: string; expiresAt: number} | null>(null)
  const [time, setTime] = useState(() => Math.floor(Date.now() / 1000))
  const [failed, setFailed] = useState(false)
  const { busy, run, error } = useAction()
  const [attempt, setAttempt] = useState(0)
  useEffect(() => {
    let live = true
    let timer: number
    let expiry = 0
    let previous = 0
    async function tick() {
      const now = Math.floor(Date.now() / 1000)
      setTime(now)
      // Clock corrections can move us back into a different TOTP interval.
      if (now >= expiry || now < previous) {
        setCurrent(null)
        try {
          const next = await api.totp(id)
          if (!live) return
          const received = Math.floor(Date.now() / 1000)
          // A response queued across a rollover must never flash the old code.
          if (received < now || received >= next.expiresAt) {
            expiry = 0
            timer = window.setTimeout(tick, 100)
            return
          }
          setTime(received)
          expiry = next.expiresAt
          setCurrent(next)
        } catch {
          if (live) setFailed(true)
          return
        }
      }
      previous = now
      if (live) timer = window.setTimeout(tick, 1000 - Date.now() % 1000)
    }
    void tick()
    return () => { live = false; window.clearTimeout(timer) }
  }, [id, attempt])
  const remaining = current ? Math.max(0, current.expiresAt - time) : 0
  return <>
    <div className="otp row between">
      <div>
        <div className="row otp-label"><Fingerprint size={16} />{t.totp}</div>
        {failed ? <button className="ghost" onClick={() => { setFailed(false); setAttempt(n => n + 1) }}>
          {t.totpRetry}
        </button> : <div className="otp-line">
          <strong>{current && remaining ? current.code.replace(/^(\d{3,4})(\d{3,4})$/, '$1 $2') : '—'}</strong>
          {remaining > 0 && <span>{t.seconds(remaining)}</span>}
        </div>}
      </div>
      <button className="icon" aria-label={t.copyTotp} title={t.copyTotp}
        disabled={busy || !remaining} onClick={() => void run(async () => {
          await api.copyTotp(id)
          notify(t.copiedTotp)
        })}><Copy size={18} /></button>
    </div>
    <Notice code={error} />
  </>
}

function Verify({ challenge, id, cancel, verified }: {
  challenge: Challenge
  id: string
  cancel: () => void
  verified: (value?: Grant) => void
}) {
  const { t } = useLanguage()
  const { busy, error, run } = useAction()
  const copy = challenge.action === 'copy'
  return <Modal title={copy ? t.copyField(challenge.label) : t.showField(challenge.label)} onClose={cancel}>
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
        ? t.verifyCopyHelp
        : challenge.field === 'all' ? t.verifyAllHelp
        : t.verifyOneHelp}</p>
      <MasterInput initial />
      <Notice code={error} />
      <div className="actions"><button type="button" onClick={cancel}>{t.cancel}</button>
        <button className="primary" disabled={busy}>{busy ? t.verifying : copy ? t.verifyCopy : t.verifyShow}</button>
      </div>
    </form>
  </Modal>
}

export function AccountDetails({ hidePassword, account, accounts, visit, favorite, onFavorite, onBack, edit, remove, exportOne, notify, disabled }: {
  hidePassword: boolean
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
  const { t, locale } = useLanguage()
  const [challenge, setChallenge] = useState<Challenge | null>(null)
  const { view, seconds, clear, generation, show } = useDisclosure(hidePassword)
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

  function notifyCurrent(message: string) {
    if (token === generation.current) notify(message)
  }
  function copyShown(field:string, label:string) {
    if (!view) return
    void run(async () => {
      try {
        await api.copyVisible(account.id,field,view.token)
        notifyCurrent(t.copiedField(label))
      } catch (err) {
        if (token !== generation.current) return
        clear()
        throw err
      }
    })
  }
  function plain(field: string, label: string, value: string) {
    const website = field.startsWith('url:')
    return value && <div className="entry-field" key={field}>
      <div className="field-body"><span>{label}</span>{website
        ? <button className="inline-link" aria-label={t.openWebsite(label, value)} disabled={busy || disabled}
            onClick={() => void run(() => api.openWebsite(account.id, Number(field.slice(4))))}>
            <span dir="ltr">{value}</span><ExternalLink size={14}/></button>
        : <div dir="auto">{value}</div>}</div>
      <button className="icon" title={t.copyField(label)} aria-label={t.copyField(label)} disabled={busy || disabled}
        onClick={() => void run(async () => {
          await api.copy(account.id, field, '')
          notifyCurrent(t.copiedField(label))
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
            : <div className="mask" aria-label={t.hidden}>••••••••••</div>}
        </div>
        {!all && <button className="icon" disabled={disabled} onClick={() => ask('reveal')}
          title={showing ? t.hideNow : t.verifyBeforeShow} aria-label={showing ? t.hideField(label) : t.showField(label)}>
          {showing ? <EyeOff size={17} /> : <Eye size={17} />}
        </button>}
        <button className="icon" disabled={disabled || busy} onClick={() => ask('copy')}
          title={showing ? t.copy : t.verifyBeforeCopy} aria-label={t.copyField(label)}><Copy size={16} /></button>
      </div>
      {codes && showing && <ol className="backup-list">
        {Array.from({length: account.backupCount}, (_, i) =>
          <li key={i}><span className="revealed" data-secret-output={'backup:'+i}/>
            {view?.usedBackups.has(i) && <small className="used-code">{t.usedCode}</small>}
            <button className="icon" disabled={busy || disabled} aria-label={t.copyBackup(i + 1)}
              onClick={() => copyShown('backup:'+i, t.backupCode)}><Copy size={16}/></button>
          </li>)}
      </ol>}
    </div>
  }
  const hasSecrets = account.hasPassword || account.hasTotp || account.keyLabels.length > 0
    || account.backupCount > 0 || account.hasSensitiveNote || account.sensitiveFields.length > 0
  const countdown = [Math.floor(seconds / 60), seconds % 60].map(n => String(n).padStart(2,'0')).join(':')
  return <article className="account">
    <button className="ghost back" onClick={onBack}><ArrowLeft size={16} />{t.back}</button>
    <div className="detail-head">
      <div className="row identity">
        <Avatar name={accountName(account, t)} />
        <div>
          <h1>{accountName(account, t)}</h1>
          {account.aliases.length > 0 && <p className="muted">{t.aliases} · {account.aliases.join(t.separator)}</p>}
        </div>
      </div>
      <div className="row tools">
        <button className={'icon star' + (favorite ? ' marked' : '')} aria-pressed={favorite}
          title={favorite ? t.unfavorite : t.favorite} aria-label={favorite ? t.unfavorite : t.favorite}
          onClick={onFavorite} disabled={disabled}><Star size={18} fill={favorite ? 'currentColor' : 'none'} /></button>
        {hasSecrets && !all && <button disabled={disabled || busy} onClick={() => {
          abandon()
          setChallenge({field:'all',label:t.allSecrets,action:'reveal'})
        }}><Eye size={15}/>{t.showAll}</button>}
        <button onClick={() => { abandon(); edit() }} disabled={disabled}><Pencil size={15} />{t.edit}</button>
      </div>
    </div>
    {all && <div className="row between exposure"><span>{t.remaining(countdown)}</span>
      <button onClick={abandon}><EyeOff size={16}/>{t.hideNow}</button></div>}
    <Notice code={error} />
    <section className="group">
      {plain('username', t.username, account.username)}
      {account.hasPassword && secret('password', t.password)}
      {account.hasTotp && focused && <Totp id={account.id} notify={notifyCurrent} />}
      {account.urls.map((url, index) => plain('url:' + index, t.website + (account.urls.length > 1 ? ' ' + (index + 1) : ''), url))}
      {plain('email', t.email, account.email)}
      {plain('phone', t.phone, account.phone)}
    </section>
    <LoginLinks account={account} accounts={accounts} visit={visit}/>
    {!!account.fields?.length && <section className="group">
      {account.fields.map((f,i) => f.sensitive ? secret('field:'+i,f.label) : plain('plain:'+i,f.label,f.value))}
    </section>}
    {(account.keyLabels.length > 0 || account.hasTotp || account.backupCount > 0) &&
      <section><h3 className="group-title">{t.recovery}</h3>
        <div className="group">
          {account.keyLabels.map((label, i) => secret('key:' + i, label || t.key + ' ' + (i + 1)))}
          {account.hasTotp && secret('totp', t.totpSecret)}
          {account.backupCount > 0 && secret('backupCodes', t.backupCount(account.backupCount))}
        </div>
      </section>}
    {(account.note || account.hasSensitiveNote) && <section>
      <h3 className="group-title">{t.notes}</h3>
      <div className="group">
        {account.note && <p className="note" dir="auto">{account.note}</p>}
        {account.hasSensitiveNote && secret('sensitiveNote', t.privateNote)}
      </div>
    </section>}
    {hasSecrets && <p className="security-note"><LockKeyhole size={13} />{view ? t.copyHelp : t.showHelp}</p>}
    <details className="security-help muted">
      <summary>{t.securityHelp}</summary>
      <p>{t.securityLimits}</p>
    </details>
    <footer className="detail-footer">
      <small>{t.updated(new Date(account.updatedAt).toLocaleString(locale, { dateStyle: 'medium', timeStyle: 'short' }))}</small>
      <div className="row">
        <button className="ghost" disabled={disabled} onClick={() => { abandon(); exportOne() }}>
          <FileDown size={16}/>{t.exportOne}</button>
        <button className="ghost danger" disabled={disabled} onClick={() => { abandon(); remove() }}>
          <Trash2 size={16}/>{t.delete}</button>
      </div>
    </footer>
    {challenge && <Verify id={account.id} challenge={challenge} cancel={abandon} verified={value => {
      if (token !== generation.current || document.hidden) {
        if (value) value.values.length = 0
        return
      }
      setChallenge(null)
      if (value === undefined) notify(t.copiedField(challenge.label))
      else show(challenge.field, value, token)
    }} />}
  </article>
}

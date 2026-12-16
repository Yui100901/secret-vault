import { useEffect, useId, useRef, useState } from 'react'
import type { ReactNode } from 'react'
import { CircleAlert, Vault, X } from 'lucide-react'
import { errorCode, type ErrorCode, type Account } from './api'
import { useLanguage, type Messages } from './i18n'

export function accountName(account: Account, t: Messages): string {
  if (account.name.trim()) return account.name
  if (account.aliases.length) return account.aliases[0]
  if (account.urls.length) {
    const url = account.urls[0]
    try { return new URL(url.includes('://') ? url : 'https://' + url).hostname || url }
    catch { return url }
  }
  return account.username || account.email || account.phone || t.unnamed
}

// Use only the public projection. Equal names and usernames may belong to
// different email addresses, and credential-only records have no contact data.
export function accountHint(a: Account, t: Messages, includeSite = false): string {
  const name = accountName(a, t)
  const contact = [a.username, a.email, a.phone, includeSite ? a.urls[0] : '']
    .filter((value, i, all) => value && value !== name && all.indexOf(value) === i)
  if (contact.length) return contact.join(' · ')
  if (a.urls[0] && a.urls[0] !== name) return a.urls[0]
  if (name !== t.unnamed) return ''
  return [
    a.hasPassword && t.password,
    a.keyLabels.length > 0 && t.key,
    a.hasTotp && t.totp,
    a.backupCount > 0 && t.backupCount(a.backupCount),
  ].filter(Boolean).join(t.separator)
}

export function matchesAccount(a: Account, term: string): boolean {
  return [a.name, a.username, a.email, a.phone, ...a.aliases, ...a.urls]
    .some(value => value.toLowerCase().includes(term))
}

export function useAction() {
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<ErrorCode>()
  const pending = useRef(false)
  async function run(task: () => Promise<void>) {
    if (pending.current) return
    pending.current = true
    setBusy(true)
    setError(undefined)
    try {
      await task()
    } catch (e) {
      const code = errorCode(e)
      if (code !== 'CANCELLED') setError(code)
    } finally {
      pending.current = false
      setBusy(false)
    }
  }
  return { busy, error, run }
}

export function MasterInput({ first, label, name = 'master', initial }: {
  first?: boolean
  label?: string
  name?: string
  initial?: boolean
}) {
  const { t } = useLanguage()
  return <label>{label ?? t.master}
    <input type="password" name={name} autoComplete="off" data-initial={initial ? '' : undefined}
      required minLength={first ? 8 : undefined} spellCheck={false}
      onInvalid={e => e.currentTarget.setCustomValidity(e.currentTarget.validity.tooShort ? t.minLength : t.required)}
      onInput={e => e.currentTarget.setCustomValidity('')}
      placeholder={first ? t.minLength : t.enterMaster} data-sensitive="" />
  </label>
}

export function takeValue(form: HTMLFormElement, name: string): string {
  const input = form.elements.namedItem(name)
  if (!(input instanceof HTMLInputElement)) return ''
  const value = input.value
  input.value = ''
  return value
}

export function clearSensitiveInputs() {
  document.querySelectorAll<HTMLInputElement | HTMLTextAreaElement>('[data-sensitive]').forEach(input => {
    input.value = ''
  })
}

export function Brand() {
  return <div className="brand">
    <span className="mark"><Vault size={23} strokeWidth={1.8} /></span>
    <strong>Secret Vault</strong>
  </div>
}

export function Notice({ code }: { code?: ErrorCode }) {
  const { t } = useLanguage()
  if (!code) return null
  return <div className="error" role="alert"><CircleAlert size={17} />{t.errors[code]}</div>
}

export function Modal({ title, children, onClose, busy, large }: {
  title: string
  children: ReactNode
  onClose: () => void
  busy?: boolean
  large?: boolean
}) {
  const { t } = useLanguage()
  const ref = useRef<HTMLDialogElement>(null)
  const label = useId()
  useEffect(() => {
    const dialog = ref.current!
    dialog.showModal()
    dialog.querySelector<HTMLElement>('[data-initial]')?.focus()
    function back(event: Event) {
      // Nested controls such as the account picker get the first chance to close.
      if (event.defaultPrevented || !dialog.open) return
      event.preventDefault()
      dialog.dispatchEvent(new Event('cancel', { cancelable: true }))
    }
    window.addEventListener('vault-back', back)
    return () => {
      window.removeEventListener('vault-back', back)
      dialog.close()
    }
  }, [])
  return <dialog ref={ref} aria-labelledby={label} className={large ? 'wide' : ''}
    onCancel={e => { e.preventDefault(); if (!busy) onClose() }}>
    <div className="dialog-head">
      <h2 id={label}>{title}</h2>
      <button className="icon" aria-label={t.close} type="button" onClick={onClose} disabled={busy}>
        <X size={19} />
      </button>
    </div>
    {children}
  </dialog>
}

export function Avatar({ name }: { name: string }) {
  const first = Array.from(name.trim())[0] ?? '?'
  return <span className={'avatar tint-' + ((first.codePointAt(0) ?? 0) % 5)} aria-hidden="true">
    {first.toUpperCase().slice(0, first.length)}
  </span>
}

import { useEffect, useId, useRef, useState } from 'react'
import type { ReactNode } from 'react'
import { CircleAlert, Vault, X } from 'lucide-react'
import type { Account } from './api'

export function accountName(account: Account): string {
  if (account.name.trim()) return account.name
  if (account.aliases.length) return account.aliases[0]
  if (account.urls.length) {
    const url = account.urls[0]
    try { return new URL(url.includes('://') ? url : 'https://' + url).hostname || url }
    catch { return url }
  }
  return account.username || account.email || account.phone || '未命名账号'
}

export function errorText(error: unknown): string {
  return error instanceof Error ? error.message : '操作失败，请重试。'
}

export function useAction() {
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  const pending = useRef(false)
  async function run(task: () => Promise<void>) {
    if (pending.current) return
    pending.current = true
    setBusy(true)
    setError('')
    try {
      await task()
    } catch (e) {
      const message = errorText(e)
      if (message !== '已取消') setError(message)
    } finally {
      pending.current = false
      setBusy(false)
    }
  }
  return { busy, error, run }
}

export function MasterInput({ first, label = '主密码', name = 'master', initial }: {
  first?: boolean
  label?: string
  name?: string
  initial?: boolean
}) {
  return <label>{label}
    <input type="password" name={name} autoComplete="off" data-initial={initial ? '' : undefined}
      required minLength={first ? 8 : undefined} spellCheck={false}
      placeholder={first ? '至少 8 个字符' : '请输入主密码'} data-sensitive="" />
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

export function Notice({ message }: { message: string }) {
  if (!message) return null
  return <div className="error" role="alert"><CircleAlert size={17} />{message}</div>
}

export function Modal({ title, children, onClose, busy, large }: {
  title: string
  children: ReactNode
  onClose: () => void
  busy?: boolean
  large?: boolean
}) {
  const ref = useRef<HTMLDialogElement>(null)
  const label = useId()
  useEffect(() => {
    const dialog = ref.current!
    dialog.showModal()
    dialog.querySelector<HTMLElement>('[data-initial]')?.focus()
    return () => dialog.close()
  }, [])
  return <dialog ref={ref} aria-labelledby={label} className={large ? 'wide' : ''}
    onCancel={e => { e.preventDefault(); if (!busy) onClose() }}>
    <div className="dialog-head">
      <h2 id={label}>{title}</h2>
      <button className="icon" aria-label="关闭" type="button" onClick={onClose} disabled={busy}>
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

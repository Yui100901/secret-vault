import { useEffect, useId, useLayoutEffect, useRef, useState } from 'react'
import { Check, Search, X } from 'lucide-react'
import type { Account } from './api'
import { useLanguage } from './i18n'
import { accountName, Avatar } from './ui'

function matches(account: Account, text: string) {
  return [account.name, ...account.aliases, ...account.urls, account.username, account.email, account.phone]
    .some(value => value.toLowerCase().includes(text))
}

function suggestions(accounts: Account[], provider: string, query: string) {
  const term = query.trim().toLowerCase()
  if (term) return accounts.filter(account => matches(account, term))
  const hint = provider.trim().toLowerCase()
  if (!hint) return accounts
  // Suggest the provider first, without hiding other accounts.
  const preferred: Account[] = []
  const others: Account[] = []
  for (const account of accounts) {
    if (matches(account, hint)) preferred.push(account)
    else others.push(account)
  }
  return preferred.concat(others)
}

function AccountLabel({ account }: { account: Account }) {
  const { t } = useLanguage()
  const name = accountName(account, t)
  const details = [account.username, account.email, account.phone]
    .filter((value, i, all) => value && value !== name && all.indexOf(value) === i)
  return <>
    <Avatar name={name}/>
    <span className="picker-identity">
      <strong dir="auto">{name}</strong>
      {details.length > 0 && <small dir="auto">{details.join(' · ')}</small>}
    </span>
  </>
}

export function AccountPicker({ accounts, provider, accountId, onSelect }: {
  accounts: Account[]
  provider: string
  accountId: string | null
  onSelect: (id: string | null) => void
}) {
  const { t } = useLanguage()
  const listId = useId()
  const picker = useRef<HTMLDivElement>(null)
  const input = useRef<HTMLInputElement>(null)
  const trigger = useRef<HTMLButtonElement>(null)
  const [open, setOpen] = useState(false)
  const [query, setQuery] = useState('')
  const [active, setActive] = useState(-1)
  const selected = accounts.find(a => a.id === accountId)
  const options = open ? suggestions(accounts, provider, query) : []
  const activeId = options[active] ? listId + '-' + active : undefined

  function search(value: string) {
    setQuery(value)
    setActive(value.trim() ? 0 : -1)
    setOpen(true)
  }
  function dismiss() {
    setOpen(false)
    setQuery('')
    setActive(-1)
  }
  function finish(id?: string) {
    if (id) onSelect(id)
    input.current?.blur()
    dismiss()
    requestAnimationFrame(() => trigger.current?.focus())
  }
  useLayoutEffect(() => {
    if (!open) return
    input.current?.focus()
    picker.current?.scrollIntoView({ block: 'nearest' })
  }, [open])
  useLayoutEffect(() => {
    if (activeId) document.getElementById(activeId)?.scrollIntoView({ block: 'nearest' })
    else document.getElementById(listId)?.scrollTo(0, 0)
  }, [listId, activeId, query])
  useEffect(() => {
    if (!open) return
    function back(event: Event) {
      event.preventDefault()
      finish()
    }
    // Collapsing on blur moves the next button between pointer down and click.
    function closeIfUnfocused() {
      if (document.activeElement !== input.current) dismiss()
    }
    document.addEventListener('click', closeIfUnfocused, true)
    document.addEventListener('keyup', closeIfUnfocused, true)
    document.addEventListener('vault-back', back)
    return () => {
      document.removeEventListener('click', closeIfUnfocused, true)
      document.removeEventListener('keyup', closeIfUnfocused, true)
      document.removeEventListener('vault-back', back)
    }
  }, [open])

  return <div ref={picker} className="account-picker">
    <div className="picker-heading">
      <span>{t.linkedAccount} <small>{t.optional}</small></span>
      {selected && !open && <button type="button" className="unlink" onClick={() => onSelect(null)}>{t.unlink}</button>}
    </div>
    {selected && !open
      ? <button type="button" ref={trigger} className="picker-selected" onClick={() => search('')}>
          <AccountLabel account={selected}/><span className="picker-change">{t.change}</span>
        </button>
      : <div className="search">
          <Search size={16}/>
          <input ref={input} role="combobox" aria-label={t.searchLinked} autoComplete="off" spellCheck={false}
            aria-autocomplete="list" aria-expanded={open} aria-controls={open ? listId : undefined}
            aria-activedescendant={activeId} disabled={!accounts.length}
            placeholder={accounts.length ? t.searchLinkedHint : t.noOthers}
            value={query} onFocus={() => search('')} onChange={e => search(e.target.value)}
            onKeyDown={e => {
              if (e.nativeEvent.isComposing || e.keyCode === 229) return
              if (e.key === 'Escape') {
                e.preventDefault()
                finish()
              } else if (e.key === 'Enter') {
                e.preventDefault()
                if (options[active]) finish(options[active].id)
              } else if ((e.key === 'ArrowDown' || e.key === 'ArrowUp') && options.length) {
                e.preventDefault()
                if (e.key === 'ArrowDown') setActive((active + 1) % options.length)
                else setActive(active <= 0 ? options.length - 1 : active - 1)
              }
            }}/>
          {query && <button className="icon" type="button" tabIndex={-1} aria-label={t.clearLinked}
            onMouseDown={e => e.preventDefault()} onClick={() => search('')}><X size={15}/></button>}
        </div>}
    {open && <div className="picker-results" onMouseDown={e => e.preventDefault()}>
      <ul role="listbox" id={listId} aria-label={t.linkOptions}>
        {options.map((a, i) => <li key={a.id} role="option" id={listId + '-' + i}
          aria-selected={a.id === accountId} className={i === active ? 'highlight' : undefined}
          onClick={() => finish(a.id)}>
          <AccountLabel account={a}/>{a.id === accountId && <Check size={16}/>}
        </li>)}
      </ul>
      {!options.length && <p role="status">{t.noMatches}</p>}
    </div>}
  </div>
}

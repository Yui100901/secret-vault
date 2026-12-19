import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { listen } from '@tauri-apps/api/event'
import {
  ArrowDown, ArrowDownToLine, ArrowUp, ArrowUpFromLine, ArrowUpDown, CheckCircle2,
  HardDrive, KeyRound, LockKeyhole, Plus, Search, Settings, ShieldCheck, Star, X,
} from 'lucide-react'
import { api, errorCode, VaultError, type ErrorCode, type Account, type Mode, type State, type View } from './api'
import { LanguageSwitch, useLanguage, type Messages } from './i18n'
import { AccountDetails } from './AccountDetails'
import { EditAccount, RemoveAccount, Transfer } from './VaultDialogs'
import { accountHint, accountName, Brand, clearSensitiveInputs, matchesAccount, MasterInput, Notice, takeValue, useAction } from './ui'
import { Snapshots } from './Snapshots'
import { QuickTotp, QuickTotpButton } from './QuickTotp'
import { SecuritySettings, SetupDevice, UnlockDevice, useDeviceStatus } from './Security'
import { GuideButton, UserGuide } from './UserGuide'
import './styles.css'
import './security.css'

type Panel = 'new' | 'edit' | 'remove' | 'import' | 'export' | 'exportOne' | 'security' | 'snapshots' | 'quick' | 'guide'
const IDLE_MS = 5 * 60 * 1000

type Enrollment = { enabled: boolean; importing: boolean }

function Welcome({ first, open, lock, enrollment, created }: {
  first: boolean
  open: (state: State, importing: boolean) => void
  lock: () => void
  enrollment?: Enrollment
  created: (result: Enrollment) => void
}) {
  const [importing, setImporting] = useState(false)
  const [restore, setRestore] = useState(false)
  const [guide, setGuide] = useState(false)
  const [enroll, setEnroll] = useState(false)
  const { t } = useLanguage()
  const { busy, error, run } = useAction()
  const { device, refresh } = useDeviceStatus()
  const [passwordOnly, setPasswordOnly] = useState(false)
  const masterForm = useRef<HTMLFormElement>(null)
  const devicePending = useRef(false)
  const blocked = passwordOnly || device?.blocked
  const enrolling = first && enroll && device?.availability === 'available'
  useEffect(() => {
    function visibility() {
      if (!document.hidden) return
      clearSensitiveInputs()
      if (devicePending.current) lock()
    }
    window.addEventListener('blur', clearSensitiveInputs)
    document.addEventListener('visibilitychange', visibility)
    return () => {
      window.removeEventListener('blur', clearSensitiveInputs)
      document.removeEventListener('visibilitychange', visibility)
    }
  }, [lock])

  function unlockDevice() {
    if (!device?.enabled || blocked || device.availability !== 'available') return
    clearSensitiveInputs()
    void run(async () => {
      devicePending.current = true
      try {
        open(await api.unlockDevice(), false)
      } catch (e) {
        const code = errorCode(e)
        const current = await refresh()
        if (code === 'DEVICE_BLOCKED' || current?.blocked) {
          setPasswordOnly(true)
          masterForm.current?.querySelector('input')?.focus()
          // A previous app version or concurrent session can still require
          // the master password. Preserve any independent Android instructions.
          if (code === 'DEVICE_COOLDOWN' || code === 'DEVICE_CREDENTIAL_REQUIRED') throw e
          return
        }
        if (code === 'AUTH') throw new VaultError('DEVICE_AUTH')
        if (code === 'UNSUPPORTED') throw new VaultError('DEVICE_UNAVAILABLE')
        throw e
      } finally {
        devicePending.current = false
      }
    })
  }
  return <main className="center-screen">
    <section className="welcome">
      <div className="row between welcome-brand"><Brand /><LanguageSwitch /></div>
      <h1>{first ? t.createTitle : t.unlockTitle}</h1>
      <p className="muted">{first
        ? t.createHelp
        : device?.enabled && !blocked && device.availability === 'available' ? t.unlockChoice : t.unlockHelp}</p>
      {first && importing && <p className="setup-help">{t.startHelp}</p>}
      {!first && enrollment && <p className="setup-help" role="status">
        {enrollment.enabled ? t.deviceCreated : t.deviceSkipped}
        {enrollment.importing && t.importAfterUnlock}
      </p>}
      {!first && (blocked
        ? <p className="warning" role="alert">{t.errors.DEVICE_BLOCKED}</p>
        : <UnlockDevice device={device} refresh={refresh} busy={busy} unlock={unlockDevice} />)}
      <form ref={masterForm} className="stack" autoComplete="off" onSubmit={e => {
        e.preventDefault()
        const master = takeValue(e.currentTarget, 'master')
        const confirmation = takeValue(e.currentTarget, 'confirm')
        void run(async () => {
          if (first && Array.from(master).length < 8) throw new VaultError('SHORT_MASTER')
          if (first && master !== confirmation) throw new VaultError('MASTER_MISMATCH')
          const state = first ? await api.create(master) : await api.unlock(master)
          if (!enrolling) { open(state, importing); return }
          // Creation succeeded. Optional enrollment must never send the user
          // back to the create form or keep a password for future retries.
          if (!masterForm.current) return
          if (document.hidden) { lock(); return }
          devicePending.current = true
          try {
            await api.enableDevice(state.version, master)
            created({ enabled: true, importing })
          } catch {
            created({ enabled: false, importing })
          } finally {
            devicePending.current = false
          }
        })
      }}>
        <MasterInput first={first} label={first ? t.setMaster : t.master} />
        {first && <MasterInput first name="confirm" label={t.confirmMaster} />}
        {first && <SetupDevice device={device} refresh={refresh} busy={busy} enabled={enroll} setEnabled={setEnroll} />}
        <Notice code={error} />
        <button className="primary" disabled={busy}><LockKeyhole size={17} />
          {busy ? t.working : enrolling ? t.createEnroll : first ? importing ? t.createImport : t.create : t.unlock}
        </button>
      </form>
      {first && <div className="setup-paths">
        <button type="button" disabled={busy} onClick={() => setImporting(!importing)}>
          {importing ? t.startNew : t.startImport}
        </button>
        <button type="button" disabled={busy} onClick={() => { clearSensitiveInputs(); setRestore(true) }}>
          {t.restoreStart}
        </button>
      </div>}
      {first && restore && <Snapshots cancel={() => setRestore(false)} lock={lock} />}
      <footer>
        <span><ShieldCheck size={15} />{t.offline}</span>
        <GuideButton disabled={busy} open={() => setGuide(true)} />
      </footer>
      {guide && <UserGuide close={() => setGuide(false)} />}
    </section>
  </main>
}

function Empty({ create, importFile }: { create: () => void; importFile: () => void }) {
  const { t } = useLanguage()
  return <div className="empty">
    <div className="empty-symbol"><KeyRound size={33} strokeWidth={1.7} /></div>
    <h2>{t.firstAccount}</h2>
    <p className="muted">{t.firstHelp}</p>
    <div className="actions">
      <button className="primary" onClick={create}><Plus size={17} />{t.addAccount}</button>
      <button onClick={importFile}><ArrowUpFromLine size={16} />{t.importFile}</button>
    </div>
  </div>
}

function filteredEntries(view: View, state: State, mode: Mode, query: string, locale: string, t: Messages): Account[] {
  const byId = new Map(state.entries.map(a => [a.id, a]))
  const ids = view === 'all' ? state.layout.allIds : state.layout.favoriteIds
  const lower = query.trim().toLowerCase()
  const items: Account[] = []
  for (const id of ids) {
    const a = byId.get(id)
    if (!a) continue
    if (lower && !matchesAccount(a, lower)) continue
    items.push(a)
  }
  if (mode === 'nameAsc') {
    const collator = new Intl.Collator(locale, { numeric: true, sensitivity: 'base' })
    items.sort((a, b) => collator.compare(accountName(a, t), accountName(b, t)))
  }
  if (mode === 'updatedDesc') items.sort((a, b) => Date.parse(b.updatedAt) - Date.parse(a.updatedAt))
  return items
}

function Vault({ initial, lock, importing }: { initial: State; lock: () => void; importing:boolean }) {
  const { locale, t } = useLanguage()
  const [state, setState] = useState(initial)
  const [view, setView] = useState<View>('all')
  const [selected, setSelected] = useState<string>()
  const [details, setDetails] = useState(false)
  const [panel, setPanel] = useState<Panel | undefined>(importing ? 'import' : undefined)
  const [query, setQuery] = useState('')
  const [message, setMessage] = useState<{ locale: string; text: string }>()
  const [compact, setCompact] = useState(() => window.matchMedia('(max-width: 780px)').matches)
  const [obscured, setObscured] = useState(false)
  const search = useRef<HTMLInputElement>(null)
  const selectedButton = useRef<HTMLButtonElement>(null)
  const picking = useRef(false)
  const pickingQr = useRef(false)
  const flash = useRef<number | undefined>(undefined)
  const { busy, error, run } = useAction()
  const { layout } = state
  const mode: Mode = view === 'all' ? layout.allMode : layout.favoritesMode
  const entries = useMemo(() => filteredEntries(view, state, mode, query, locale, t),
    [view, state, mode, query, locale, t])
  const favoriteIds = useMemo(() => new Set(layout.favoriteIds), [layout])
  const account = entries.find(a => a.id === selected) ?? entries[0]
  const filtered = !!query.trim()
  const reorder = mode === 'manual' && !filtered
  const showDetails = !compact || details
  useEffect(() => {
    // Returning from a linked account, clearing a filter, or changing the sort
    // can put the selected row far outside the visible portion of the list.
    if (!compact || !details) selectedButton.current?.scrollIntoView({ block: 'nearest' })
  }, [compact, details, selected, view, mode, locale, filtered])
  function notify(text: string) {
    setMessage({ locale, text })
    window.clearTimeout(flash.current)
    flash.current = window.setTimeout(() => setMessage(undefined), 3200)
  }
  useEffect(() => {
    const media = window.matchMedia('(max-width: 780px)')
    function resize() { setCompact(media.matches) }
    media.addEventListener('change', resize)
    return () => {
      media.removeEventListener('change', resize)
      window.clearTimeout(flash.current)
    }
  }, [])

  useEffect(() => {
    let live = true
    let last = Date.now()
    let lastMonotonic = performance.now()
    let lastTouch = lastMonotonic
    const idle = () => Date.now() - last >= IDLE_MS || performance.now() - lastMonotonic >= IDLE_MS
    function activity(event: Event) {
      if (!event.isTrusted || document.hidden || picking.current) return
      if (idle()) { lock(); return }
      last = Date.now()
      lastMonotonic = performance.now()
      // Coalesce bursts within one expiry tick, never send timer-driven touches.
      if (lastMonotonic - lastTouch >= 1000) {
        lastTouch = lastMonotonic
        void api.touch().catch(() => { if (live) lock() })
      }
    }
    function clearDrafts() {
      // A visible Android fill sheet keeps the draft attached. A hidden
      // document still takes the ordinary lock path below.
      if (pickingQr.current || (!document.hidden && document.querySelector('form[data-new-login][data-filling]'))) return
      clearSensitiveInputs()
    }
    function visibility() {
      if (document.hidden) {
        clearDrafts()
        setObscured(true)
        if (!picking.current) lock()
      } else {
        if (idle()) lock()
        if (!pickingQr.current) setObscured(false)
      }
    }
    const events = ['pointerdown', 'keydown', 'wheel', 'touchstart'] as const
    for (const event of events) window.addEventListener(event, activity, { capture: true, passive: true })
    document.addEventListener('visibilitychange', visibility)
    window.addEventListener('vault-locked', lock)
    window.addEventListener('blur', clearDrafts)
    const timer = window.setInterval(() => {
      if (idle()) lock()
    }, 1000)
    return () => {
      live = false
      window.clearInterval(timer)
      for (const event of events) window.removeEventListener(event, activity, true)
      document.removeEventListener('visibilitychange', visibility)
      window.removeEventListener('vault-locked', lock)
      window.removeEventListener('blur', clearDrafts)
    }
  }, [lock])

  useEffect(() => {
    function back(event: Event) {
      if (event.defaultPrevented || document.querySelector('dialog[open]')) return
      event.preventDefault()
      if (picking.current) return
      if (compact && details) {
        setDetails(false)
      } else if (query) {
        setQuery('')
      } else {
        lock()
      }
    }
    function shortcut(event: KeyboardEvent) {
      if (event.defaultPrevented || event.isComposing || event.altKey || event.shiftKey ||
          (!event.metaKey && !event.ctrlKey)) return
      const key = event.key.toLowerCase()
      if (!['l', 'f', 'n'].includes(key)) return
      event.preventDefault()
      if (event.repeat) return
      if (key === 'l') { lock(); return }
      if (picking.current || busy || document.querySelector('dialog[open]')) return
      if (key === 'f') {
        setDetails(false)
        window.requestAnimationFrame(() => {
          search.current?.focus()
          search.current?.select()
        })
      } else {
        setPanel('new')
      }
    }
    window.addEventListener('vault-back', back)
    window.addEventListener('keydown', shortcut)
    return () => {
      window.removeEventListener('vault-back', back)
      window.removeEventListener('keydown', shortcut)
    }
  }, [busy, compact, details, lock, query])

  function visit(id:string) {
    setView('all')
    setQuery('')
    setSelected(id)
    setDetails(true)
  }
  function commit(next: State, text: string, id?: string) {
    setState(next)
    setPanel(undefined)
    notify(text)
    if (panel === 'new' || panel === 'quick' || panel === 'edit') {
      const newId = id ?? next.layout.allIds.find(k => !layout.allIds.includes(k))
      setQuery('')
      if (panel === 'new' || panel === 'quick') setView('all')
      setSelected(newId)
      setDetails(true)
    } else {
      if (panel === 'import') {
        setView('all')
        setQuery('')
      }
      setDetails(false)
    }
  }
  const close = () => setPanel(undefined)
  const dialogs = { cancel: close, commit, version:state.version }
  function coverQr(open: boolean) {
    if (open) {
      document.querySelectorAll<HTMLInputElement>('dialog [name=master], dialog [name=previewMaster]')
        .forEach(field => { field.value = '' })
    }
    picking.current = pickingQr.current = open
    if (!open && document.hidden) lock()
    else setObscured(open)
  }
  function switchView(nextView: View) {
    setView(nextView)
    setDetails(false)
  }
  function toggle(a: Account) {
    const on = !favoriteIds.has(a.id)
    void run(async () => {
      setState(await api.favorite(a.id, on))
      if (!on && view === 'favorites' && a.id === account?.id) setDetails(false)
      notify(on ? t.addedFavorite : t.removedFavorite)
    })
  }
  function move(index: number, step: number) {
    if (!reorder || busy) return
    const ids = [...(view === 'all' ? layout.allIds : layout.favoriteIds)]
    const target = index + step
    if (target < 0 || target >= ids.length) return
    ;[ids[index], ids[target]] = [ids[target], ids[index]]
    void run(async () => {
      setState(await api.order(view, ids))
      notify(t.moved(target + 1))
    })
  }
  return <div className={'shell' + (obscured ? ' obscured' : '')}>
    <header className="toolbar">
      <Brand />
      <div className="row">
        <LanguageSwitch onSwitch={() => {
          // The first account can change when the collation order changes.
          if (showDetails && account) setSelected(account.id)
          setMessage(undefined)
        }} />
        <button className="ghost" title={t.importAccounts} aria-label={t.importAccounts} disabled={busy} onClick={() => setPanel('import')}>
          <ArrowUpFromLine size={17} /><span>{t.import}</span>
        </button>
        <button className="ghost" title={t.exportAll} aria-label={t.exportAll} disabled={busy || !state.entries.length}
          onClick={() => setPanel('export')}><ArrowDownToLine size={17} /><span>{t.export}</span></button>
        <button className="ghost" title={t.snapshots} aria-label={t.snapshots} disabled={busy}
          onClick={() => setPanel('snapshots')}><HardDrive size={17} /><span>{t.backupShort}</span></button>
        <button className="ghost" title={t.securitySettings} aria-label={t.securitySettings} disabled={busy}
          onClick={() => setPanel('security')}><Settings size={17} /><span>{t.settings}</span></button>
        <button aria-label={t.lockVault} title={t.lockVault} onClick={lock}><LockKeyhole size={16} /><span>{t.lock}</span></button>
      </div>
    </header>
    {error && <Notice code={error} />}
    <main className="workspace">
      <section className="sidebar" hidden={compact && details} aria-label={t.accountList}>
        <div className="list-head">
          <div className="row between">
            <h2>{t.myAccounts}</h2>
            <div className="row">
              <QuickTotpButton disabled={busy} onClick={() => setPanel('quick')} />
              <button className="primary" disabled={busy} onClick={() => setPanel('new')}><Plus size={16} />{t.new}</button>
            </div>
          </div>
          <div className="search">
            <Search size={17} />
            <input ref={search} aria-label={t.searchAccounts} placeholder={t.searchHint} spellCheck={false}
              autoComplete="off" autoCapitalize="none" value={query} onChange={e => setQuery(e.target.value)} />
            {query && <button className="icon" aria-label={t.clearSearch} onClick={() => setQuery('')}><X size={16} /></button>}
          </div>
          <div className="row between list-controls">
            <nav aria-label={t.switchList}>
              <button aria-pressed={view === 'all'} onClick={() => switchView('all')}>{t.all} <span>{layout.allIds.length}</span></button>
              <button aria-pressed={view === 'favorites'} onClick={() => switchView('favorites')}>{t.favorites} <span>{layout.favoriteIds.length}</span></button>
            </nav>
            <label className="sort"><ArrowUpDown size={13} />
              <select value={mode} disabled={busy} aria-label={t.sortList} onChange={e => {
                const choice = e.target.value as Mode
                void run(async () => setState(await api.sort(view, choice)))
              }}>
                <option value="manual">{t.manual}</option>
                <option value="nameAsc">{t.byName}</option>
                <option value="updatedDesc">{t.byDate}</option>
              </select>
            </label>
          </div>
          {query.trim() && <small>{t.matches(entries.length)}</small>}
        </div>
        <div className="account-list">
          {entries.map((a, index) => {
            const marked = favoriteIds.has(a.id)
            const name = accountName(a, t)
            const active = compact ? selected === a.id : account?.id === a.id
            const hint = accountHint(a, t)
            const hintId = hint ? 'account-hint-' + a.id : undefined
            return <div className={'list-row' + (active ? ' active' : '')} key={a.id}>
              <button className={'icon star' + (marked ? ' marked' : '')} disabled={busy}
                title={marked ? t.unfavorite : t.favorite} aria-label={marked ? t.unfavoriteName(name) : t.favoriteName(name)}
                aria-pressed={marked} aria-describedby={hintId} onClick={() => toggle(a)}><Star size={17} fill={marked ? 'currentColor' : 'none'} /></button>
              <button className="select-entry" ref={active ? selectedButton : undefined} aria-current={active}
                onClick={() => { setSelected(a.id); setDetails(true) }}>
                <strong>{name}</strong><span id={hintId} title={hint || undefined}>{hint || t.viewDetails}</span>
              </button>
              {mode === 'manual' && <div className="moves">
                <button className="icon" aria-label={t.upName(name)} aria-describedby={hintId} title={t.up} disabled={!reorder || busy || index === 0}
                  onClick={() => move(index, -1)}><ArrowUp size={15}/></button>
                <button className="icon" aria-label={t.downName(name)} aria-describedby={hintId} title={t.down} disabled={!reorder || busy || index === entries.length - 1}
                  onClick={() => move(index, 1)}><ArrowDown size={15}/></button>
              </div>}
            </div>
          })}
          {!entries.length && <div className="list-empty muted">
            {query.trim() ? t.noMatches : view === 'favorites' ? t.starHint :
              compact ? <Empty create={() => setPanel('new')} importFile={() => setPanel('import')} /> : t.noAccounts}
          </div>}
        </div>
        <footer className="side-note">
          <span><ShieldCheck size={15} />{t.autoLock}</span>
          <GuideButton disabled={busy} open={() => setPanel('guide')} />
        </footer>
      </section>
      {showDetails && <section key={account?.id} className="detail-pane" aria-label={t.details}>
        {account ? !panel && <AccountDetails account={account} accounts={state.entries} visit={visit} key={account.id + ':' + account.updatedAt}
          favorite={favoriteIds.has(account.id)} onFavorite={() => toggle(account)} onBack={() => setDetails(false)}
          edit={() => setPanel('edit')} remove={() => setPanel('remove')} exportOne={() => setPanel('exportOne')}
          notify={notify} disabled={busy} /> :
          !state.entries.length ? <Empty create={() => setPanel('new')} importFile={() => setPanel('import')} /> :
          <div className="empty">
            <div className="empty-symbol">{query.trim() ? <Search size={28} /> : <Star size={28} />}</div>
            <h2>{query.trim() ? t.noMatches : t.noFavorites}</h2>
            <button onClick={() => { setQuery(''); switchView('all') }}>{t.viewAll}</button>
          </div>}
      </section>}
    </main>
    {message?.locale === locale && <div className="toast" role="status"><CheckCircle2 size={16}/>{message.text}</div>}
    {panel === 'snapshots' && <Snapshots version={state.version} cancel={close} lock={lock}
      saved={text => { close(); notify(text) }} picking={value => {
        picking.current = value
        if (!value && document.hidden) lock()
      }} />}
    {panel === 'guide' && <UserGuide close={close} />}
    {panel === 'security' && <SecuritySettings version={state.version} cancel={close} lock={lock} />}
    {panel === 'quick' && <QuickTotp {...dialogs} picking={coverQr} />}
    {(panel === 'new' || panel === 'edit') && <EditAccount {...dialogs}
      key={panel === 'edit' ? account?.id : 'new'} accounts={state.entries} account={panel === 'edit' ? account : undefined}
      picking={coverQr} />}
    {panel === 'remove' && account && <RemoveAccount {...dialogs} accounts={state.entries} account={account} />}
    {(panel === 'import' || panel === 'export' || panel === 'exportOne') && <Transfer {...dialogs} accounts={state.entries}
      exporting={panel !== 'import'} account={panel === 'exportOne' ? account : undefined}
      done={text => { close(); notify(text) }} picking={value => {
        picking.current = value
        if (!value && document.hidden) lock()
      }} />}
  </div>
}

export default function App() {
  const { t } = useLanguage()
  const [status, setStatus] = useState<'loading' | 'empty' | 'locked' | 'error'>('loading')
  const [initial, setInitial] = useState<State>()
  const [enrollment, setEnrollment] = useState<Enrollment>()
  const [importing, setImporting] = useState(false)
  const [error, setError] = useState<ErrorCode>()
  const [retry, setRetry] = useState(0)
  const locking = useRef(false)
  // Invalidate callbacks synchronously. Keep the key in state as well so
  // React cannot reuse the old Welcome if loading → locked is batched.
  const generation = useRef(0)
  const [screenGeneration, setScreenGeneration] = useState(0)

  const failed = useCallback((e: unknown) => {
    setError(errorCode(e)); setStatus('error')
  }, [])
  const check = useCallback(async () => {
    const token = generation.current
    setStatus('loading')
    try {
      const result = await api.status()
      if (result === 'open') await api.lock()
      if (token === generation.current) setStatus(result === 'empty' ? 'empty' : 'locked')
    } catch (e) { if (token === generation.current) failed(e) }
  }, [failed])

  const lock = useCallback(() => {
    if (locking.current) return
    locking.current = true
    generation.current++
    setScreenGeneration(generation.current)
    clearSensitiveInputs()
    setInitial(undefined)
    setStatus('loading')
    void api.lock().then(check).catch(failed).finally(() => { locking.current = false })
  }, [check, failed])

  useEffect(() => {
    let active = true
    const subscription = listen('vault-locked', lock)
    void subscription.then(() => {
      if (active) void check()
    }).catch(() => {
      if (active) failed(new VaultError('EVENTS'))
    })
    return () => {
      active = false
      void subscription.then(stop => stop()).catch(() => {})
    }
  }, [check, failed, lock, retry])

  if (initial) return <Vault initial={initial} lock={lock} importing={importing} />
  if (status === 'empty' || status === 'locked') {
    const token = screenGeneration
    return <Welcome key={token} first={status === 'empty'} lock={lock} enrollment={enrollment} created={result => {
      if (token !== generation.current || locking.current) return
      setEnrollment(result)
      lock()
    }} open={(state, importing) => {
      if (token !== generation.current || locking.current) return
      if (document.hidden) { lock(); return }
      setImporting(enrollment?.importing ?? importing)
      setEnrollment(undefined)
      setInitial(state)
    }} />
  }
  return <main className="center-screen">
    {status === 'error'
      ? <section className="welcome"><div className="row between welcome-brand"><Brand /><LanguageSwitch /></div><div className="stack">
        <Notice code={error} /><button onClick={() => { setStatus('loading'); setRetry(n => n + 1) }}>{t.retry}</button>
      </div></section> : <Brand />}
  </main>
}

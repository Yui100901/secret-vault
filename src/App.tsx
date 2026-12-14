import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { listen } from '@tauri-apps/api/event'
import {
  ArrowDown, ArrowDownToLine, ArrowUp, ArrowUpFromLine, ArrowUpDown, CheckCircle2,
  KeyRound, LockKeyhole, Plus, Search, ShieldCheck, Star, X,
} from 'lucide-react'
import { api, type Account, type Mode, type State, type View } from './api'
import { AccountDetails } from './AccountDetails'
import { ChangeMaster, EditAccount, RemoveAccount, Transfer } from './VaultDialogs'
import { accountName, Brand, clearSensitiveInputs, errorText, MasterInput, Notice, takeValue, useAction } from './ui'
import './styles.css'

type Panel = 'new' | 'edit' | 'remove' | 'import' | 'export' | 'exportOne' | 'master'
const IDLE_MS = 5 * 60 * 1000
const collator = new Intl.Collator('zh-CN', { numeric: true, sensitivity: 'base' })

function Welcome({ first, open }: { first: boolean; open: (state: State) => void }) {
  const { busy, error, run } = useAction()
  useEffect(() => {
    window.addEventListener('blur', clearSensitiveInputs)
    return () => window.removeEventListener('blur', clearSensitiveInputs)
  }, [])
  return <main className="center-screen">
    <section className="welcome">
      <Brand />
      <h1>{first ? '创建个人密码本' : '解锁密码本'}</h1>
      <p className="muted">{first
        ? '请记住主密码。它用于解锁密码本和查看敏感内容，忘记后无法找回。'
        : '输入主密码，访问本机保存的账号。'}</p>
      <form className="stack" autoComplete="off" onSubmit={e => {
        e.preventDefault()
        const master = takeValue(e.currentTarget, 'master')
        const confirmation = takeValue(e.currentTarget, 'confirm')
        void run(async () => {
          if (first && Array.from(master).length < 8) throw new Error('主密码至少需要 8 个字符。')
          if (first && master !== confirmation) throw new Error('两次输入的主密码不一致。')
          open(first ? await api.create(master) : await api.unlock(master))
        })
      }}>
        <MasterInput first={first} label={first ? '设置主密码' : '主密码'} />
        {first && <MasterInput first name="confirm" label="确认主密码" />}
        <Notice message={error} />
        <button className="primary" disabled={busy}><LockKeyhole size={17} />
          {busy ? '处理中…' : first ? '创建并进入' : '解锁'}
        </button>
      </form>
      <footer><ShieldCheck size={15} />本机加密存储 · 离线可用</footer>
    </section>
  </main>
}

function Empty({ create, importFile }: { create: () => void; importFile: () => void }) {
  return <div className="empty">
    <div className="empty-symbol"><KeyRound size={33} strokeWidth={1.7} /></div>
    <h2>保存你的第一个账号</h2>
    <p className="muted">添加登录信息，或从浏览器导出的 CSV 文件导入。</p>
    <div className="actions">
      <button className="primary" onClick={create}><Plus size={17} />新增账号</button>
      <button onClick={importFile}><ArrowUpFromLine size={16} />导入文件</button>
    </div>
  </div>
}

function filteredEntries(view: View, state: State, mode: Mode, query: string): Account[] {
  const byId = new Map(state.entries.map(a => [a.id, a]))
  const ids = view === 'all' ? state.layout.allIds : state.layout.favoriteIds
  const lower = query.trim().toLowerCase()
  const items: Account[] = []
  for (const id of ids) {
    const a = byId.get(id)
    if (!a) continue
    if (lower && ![a.name, a.username, a.email, a.phone, ...a.aliases, ...a.urls]
      .some(v => v.toLowerCase().includes(lower))) continue
    items.push(a)
  }
  if (mode === 'nameAsc') items.sort((a, b) => collator.compare(accountName(a), accountName(b)))
  if (mode === 'updatedDesc') items.sort((a, b) => Date.parse(b.updatedAt) - Date.parse(a.updatedAt))
  return items
}

function Vault({ initial, lock }: { initial: State; lock: () => void }) {
  const [state, setState] = useState(initial)
  const [view, setView] = useState<View>('all')
  const [selected, setSelected] = useState<string>()
  const [details, setDetails] = useState(false)
  const [panel, setPanel] = useState<Panel>()
  const [query, setQuery] = useState('')
  const [message, setMessage] = useState('')
  const [compact, setCompact] = useState(() => window.matchMedia('(max-width: 780px)').matches)
  const [obscured, setObscured] = useState(false)
  const search = useRef<HTMLInputElement>(null)
  const picking = useRef(false)
  const flash = useRef<number | undefined>(undefined)
  const { busy, error, run } = useAction()
  const { layout } = state
  const mode: Mode = view === 'all' ? layout.allMode : layout.favoritesMode
  const entries = useMemo(() => filteredEntries(view, state, mode, query), [view, state, mode, query])
  const favoriteIds = useMemo(() => new Set(layout.favoriteIds), [layout])
  const account = entries.find(a => a.id === selected) ?? entries[0]
  const reorder = mode === 'manual' && !query.trim()
  const showDetails = !compact || details
  function notify(text: string) {
    setMessage(text)
    window.clearTimeout(flash.current)
    flash.current = window.setTimeout(() => setMessage(''), 3200)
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
    let lastTouch = last
    function activity(event: Event) {
      if (!event.isTrusted || document.hidden || picking.current) return
      const now = Date.now()
      if (now - last >= IDLE_MS) { lock(); return }
      last = now
      if (now - lastTouch >= 30000) {
        lastTouch = now
        void api.touch().catch(() => { if (live) lock() })
      }
    }
    function visibility() {
      if (document.hidden) {
        clearSensitiveInputs()
        setObscured(true)
        if (!picking.current) lock()
      } else {
        if (Date.now() - last >= IDLE_MS) lock()
        setObscured(false)
      }
    }
    const events = ['pointerdown', 'keydown', 'wheel', 'touchstart'] as const
    for (const event of events) window.addEventListener(event, activity, { capture: true, passive: true })
    document.addEventListener('visibilitychange', visibility)
    window.addEventListener('vault-locked', lock)
    window.addEventListener('blur', clearSensitiveInputs)
    const timer = window.setInterval(() => {
      if (Date.now() - last >= IDLE_MS) lock()
    }, 1000)
    return () => {
      live = false
      window.clearInterval(timer)
      for (const event of events) window.removeEventListener(event, activity, true)
      document.removeEventListener('visibilitychange', visibility)
      window.removeEventListener('vault-locked', lock)
      window.removeEventListener('blur', clearSensitiveInputs)
    }
  }, [lock])

  useEffect(() => {
    function back(event: Event) {
      if (event.defaultPrevented || picking.current) return
      const dialog = document.querySelector('dialog[open]')
      if (dialog) {
        // Use the same cancellation rules as Escape, including busy dialogs.
        dialog.dispatchEvent(new Event('cancel', { cancelable: true }))
      } else if (compact && details) {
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
    document.querySelector('.detail-pane')?.scrollTo(0,0)
  }
  function commit(next: State, text: string, id?: string) {
    setState(next)
    setPanel(undefined)
    notify(text)
    if (panel === 'new' || panel === 'edit') {
      const newId = id ?? next.layout.allIds.find(k => !layout.allIds.includes(k))
      setQuery('')
      if (panel === 'new') setView('all')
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
  const dialogs = { cancel: close, commit }
  function switchView(nextView: View) {
    setView(nextView)
    setDetails(false)
  }
  function toggle(a: Account) {
    const on = !favoriteIds.has(a.id)
    void run(async () => {
      setState(await api.favorite(a.id, on))
      if (!on && view === 'favorites' && a.id === account?.id) setDetails(false)
      notify(on ? '已加入收藏' : '已取消收藏')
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
      notify('已移到第 ' + (target + 1) + ' 位')
    })
  }
  return <div className={'shell' + (obscured ? ' obscured' : '')}>
    <header className="toolbar">
      <Brand />
      <div className="row">
        <button className="ghost" title="导入账号" aria-label="导入账号" disabled={busy} onClick={() => setPanel('import')}>
          <ArrowUpFromLine size={17} /><span>导入</span>
        </button>
        <button className="ghost" title="导出全部账号" aria-label="导出全部账号" disabled={busy || !state.entries.length}
          onClick={() => setPanel('export')}><ArrowDownToLine size={17} /><span>导出</span></button>
        <button className="ghost" title="修改主密码" aria-label="修改主密码" disabled={busy}
          onClick={() => setPanel('master')}><KeyRound size={17} /><span>修改主密码</span></button>
        <button aria-label="锁定密码本" title="锁定密码本" onClick={lock}><LockKeyhole size={16} /><span>锁定</span></button>
      </div>
    </header>
    {error && <Notice message={error} />}
    <main className="workspace">
      <section className="sidebar" hidden={compact && details} aria-label="账号列表">
        <div className="list-head">
          <div className="row between">
            <h2>我的账号</h2>
            <button className="primary" disabled={busy} onClick={() => setPanel('new')}><Plus size={16} />新增</button>
          </div>
          <div className="search">
            <Search size={17} />
            <input ref={search} aria-label="搜索账号" placeholder="搜索名称、网址或联系方式" spellCheck={false}
              autoComplete="off" autoCapitalize="none" value={query} onChange={e => setQuery(e.target.value)} />
            {query && <button className="icon" aria-label="清空搜索" onClick={() => setQuery('')}><X size={16} /></button>}
          </div>
          <div className="row between list-controls">
            <nav aria-label="切换列表">
              <button aria-pressed={view === 'all'} onClick={() => switchView('all')}>全部 <span>{layout.allIds.length}</span></button>
              <button aria-pressed={view === 'favorites'} onClick={() => switchView('favorites')}>收藏 <span>{layout.favoriteIds.length}</span></button>
            </nav>
            <label className="sort"><ArrowUpDown size={13} />
              <select value={mode} disabled={busy} aria-label="当前列表排序" onChange={e => {
                const choice = e.target.value as Mode
                void run(async () => setState(await api.sort(view, choice)))
              }}>
                <option value="manual">手动排序</option>
                <option value="nameAsc">名称升序</option>
                <option value="updatedDesc">最近更新</option>
              </select>
            </label>
          </div>
          {query.trim() && <small>匹配 {entries.length} 条 · 搜索时暂停调序</small>}
        </div>
        <div className="account-list">
          {entries.map((a, index) => {
            const marked = favoriteIds.has(a.id)
            const name = accountName(a)
            const active = !compact && account?.id === a.id
            return <div className={'list-row' + (active ? ' active' : '')} key={a.id}>
              <button className={'icon star' + (marked ? ' marked' : '')} disabled={busy}
                title={marked ? '取消收藏' : '加入收藏'} aria-label={(marked ? '取消收藏 ' : '收藏 ') + name}
                aria-pressed={marked} onClick={() => toggle(a)}><Star size={17} fill={marked ? 'currentColor' : 'none'} /></button>
              <button className="select-entry" aria-current={active} onClick={() => { setSelected(a.id); setDetails(true) }}>
                <strong>{name}</strong><span>{[a.username, a.email, a.phone, a.urls[0]].find(v => v && v !== name) || '查看详情'}</span>
              </button>
              {mode === 'manual' && <div className="moves">
                <button className="icon" aria-label={'上移 ' + name} title="上移" disabled={!reorder || busy || index === 0}
                  onClick={() => move(index, -1)}><ArrowUp size={15}/></button>
                <button className="icon" aria-label={'下移 ' + name} title="下移" disabled={!reorder || busy || index === entries.length - 1}
                  onClick={() => move(index, 1)}><ArrowDown size={15}/></button>
              </div>}
            </div>
          })}
          {!entries.length && <div className="list-empty muted">
            {query.trim() ? '没有匹配的账号' : view === 'favorites' ? '点击账号旁的星标即可收藏' :
              compact ? <Empty create={() => setPanel('new')} importFile={() => setPanel('import')} /> : '还没有账号'}
          </div>}
        </div>
        <footer className="side-note"><ShieldCheck size={15} />本机加密 · 闲置 5 分钟后锁定</footer>
      </section>
      {showDetails && <section className="detail-pane" aria-label="账号详情">
        {account ? !panel && <AccountDetails account={account} accounts={state.entries} visit={visit} key={account.id + ':' + account.updatedAt}
          favorite={favoriteIds.has(account.id)} onFavorite={() => toggle(account)} onBack={() => setDetails(false)}
          edit={() => setPanel('edit')} remove={() => setPanel('remove')} exportOne={() => setPanel('exportOne')}
          notify={notify} disabled={busy} /> :
          !state.entries.length ? <Empty create={() => setPanel('new')} importFile={() => setPanel('import')} /> :
          <div className="empty">
            <div className="empty-symbol">{query.trim() ? <Search size={28} /> : <Star size={28} />}</div>
            <h2>{query.trim() ? '没有匹配的账号' : '还没有收藏'}</h2>
            <button onClick={() => { setQuery(''); switchView('all') }}>查看全部账号</button>
          </div>}
      </section>}
    </main>
    {message && <div className="toast" role="status"><CheckCircle2 size={16}/>{message}</div>}
    {panel === 'master' && <ChangeMaster cancel={close} lock={lock} />}
    {(panel === 'new' || panel === 'edit') && <EditAccount {...dialogs} accounts={state.entries} account={panel === 'edit' ? account : undefined} />}
    {panel === 'remove' && account && <RemoveAccount {...dialogs} accounts={state.entries} account={account} />}
    {(panel === 'import' || panel === 'export' || panel === 'exportOne') && <Transfer {...dialogs}
      exporting={panel !== 'import'} account={panel === 'exportOne' ? account : undefined}
      done={text => { close(); notify(text) }} picking={value => {
        picking.current = value
        if (!value && document.hidden) lock()
      }} />}
  </div>
}

export default function App() {
  const [status, setStatus] = useState<'loading' | 'empty' | 'locked' | 'error'>('loading')
  const [initial, setInitial] = useState<State>()
  const [error, setError] = useState('')
  const [retry, setRetry] = useState(0)
  const locking = useRef(false)
  const generation = useRef(0)

  const failed = useCallback((e: unknown) => {
    setError(errorText(e)); setStatus('error')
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
    clearSensitiveInputs()
    setInitial(undefined)
    setStatus('loading')
    void api.lock().then(check).catch(failed).finally(() => { locking.current = false })
  }, [check, failed])

  useEffect(() => {
    let active = true
    const subscriptions = [
      listen('vault-locked', lock),
      listen('vault-back', () => document.dispatchEvent(new Event('vault-back', { bubbles: true, cancelable: true }))),
    ]
    void Promise.all(subscriptions).then(() => {
      if (active) void check()
    }).catch(() => {
      if (active) failed(new Error('无法监听系统锁定事件。请在 Secret Vault 应用中重试。'))
    })
    return () => {
      active = false
      for (const sub of subscriptions) void sub.then(stop => stop()).catch(() => {})
    }
  }, [check, failed, lock, retry])

  if (initial) return <Vault initial={initial} lock={lock} />
  if (status === 'empty' || status === 'locked') {
    const token = generation.current
    return <Welcome first={status === 'empty'} open={state => {
      if (token !== generation.current || locking.current) return
      if (document.hidden) lock()
      else setInitial(state)
    }} />
  }
  return <main className="center-screen">
    {status === 'error'
      ? <section className="welcome"><Brand /><div className="stack">
        <Notice message={error} /><button onClick={() => { setStatus('loading'); setRetry(n => n + 1) }}>重试</button>
      </div></section> : <Brand />}
  </main>
}

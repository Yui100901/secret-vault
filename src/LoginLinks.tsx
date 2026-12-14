import { useState } from 'react'
import { ArrowUpRight, Link2, Plus, X } from 'lucide-react'
import type { Account, LoginLink } from './api'
import { accountName } from './ui'

export function identity(a: Account) {
  return [accountName(a), a.username || a.email || a.phone].filter(Boolean).join(' · ')
}

export function LoginEditor({ links, accounts, change }: {
  links: LoginLink[]; accounts: Account[]; change: (links:LoginLink[]) => void
}) {
  const [search, setSearch] = useState('')
  const matches = (a: Account) => [identity(a), a.email, ...a.urls, ...a.aliases].join(' ')
    .toLowerCase().includes(search.trim().toLowerCase())
  function update(i: number, patch: Partial<LoginLink>) {
    change(links.map((link, j) => j === i ? {...link, ...patch} : link))
  }
  return <section className="stack">
    <div className="row between">
      <h3>第三方登录</h3>
      <button type="button" onClick={() => change([...links,{provider:'', accountId:null}])}>
        <Plus size={16}/>添加登录方式</button>
    </div>
    {!!links.length && <>
      <small>可与独立密码同时使用。只记录登录关系，不会发起授权或复制对方的凭据。</small>
      {accounts.length > 0 && <input aria-label="搜索可关联账号" placeholder="搜索可关联账号的名称、网址或邮箱"
        value={search} onChange={e => setSearch(e.target.value)} />}
      <datalist id="providers">{['GitHub','Google','Apple','Microsoft','微信','企业 SSO'].map(p => <option key={p} value={p}/>)}</datalist>
      {links.map((link,i) => <div className="login-editor" key={i}>
        <label>提供方<input list="providers" placeholder="例如 GitHub" required value={link.provider}
          onChange={e => update(i,{provider:e.target.value})}/></label>
        <label>关联账号<select value={link.accountId ?? ''} onChange={e => update(i,{accountId:e.target.value || null})}>
          <option value="">只记提供方，稍后关联</option>
          {accounts.filter(a => a.id === link.accountId || matches(a)).map(a =>
            <option value={a.id} key={a.id}>{identity(a)}</option>)}
        </select></label>
        <button type="button" className="icon" aria-label={'移除登录方式 '+(i+1)}
          onClick={() => change(links.filter((_,j) => i !== j))}><X size={16}/></button>
      </div>)}
    </>}
  </section>
}

export function LoginLinks({ account, accounts, visit }: {
  account: Account; accounts:Account[]; visit:(id:string) => void
}) {
  const usedBy = accounts.filter(a => a.loginLinks.some(l => l.accountId === account.id))
  if (!account.loginLinks.length && !usedBy.length) return null
  function link(label:string, target?:Account) {
    return <div className="entry-field" key={JSON.stringify([label,target?.id])}>
      <Link2 size={17}/>
      <div className="field-body"><span>{label}</span>
        {target ? <button className="inline-link" onClick={() => visit(target.id)}>
          {identity(target)}<ArrowUpRight size={16}/></button> : <div>待关联</div>}
      </div>
    </div>
  }
  return <section><h3 className="group-title">关联登录</h3><div className="group relations">
    {account.loginLinks.map(l => link('通过 ' + l.provider + ' 登录',accounts.find(a => a.id === l.accountId)))}
    {usedBy.map(a => link('用于登录',a))}
  </div></section>
}

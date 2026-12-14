import { ArrowUpRight, Link2, Plus, Trash2 } from 'lucide-react'
import type { Account, LoginLink } from './api'
import { AccountPicker } from './AccountPicker'
import { accountName } from './ui'

export function identity(a: Account) {
  return [accountName(a), a.username || a.email || a.phone].filter(Boolean).join(' · ')
}

export function LoginEditor({ links, accounts, change }: {
  links: LoginLink[]; accounts: Account[]; change: (links:LoginLink[]) => void
}) {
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
      <small>只填提供方也可以保存。关联账号仅记录登录关系，不会发起授权。</small>
      <datalist id="providers">{['GitHub','Google','Apple','Microsoft','微信','企业 SSO'].map(p => <option key={p} value={p}/>)}</datalist>
      {links.map((link,i) => <div className="login-editor" key={i}>
        <label>提供方<input list="providers" placeholder="例如 GitHub" required value={link.provider}
          onChange={e => update(i,{provider:e.target.value})}/></label>
        <AccountPicker accounts={accounts} provider={link.provider} accountId={link.accountId}
          onSelect={accountId => update(i, {accountId})}/>
        <button type="button" className="icon remove-login" title="移除登录方式" aria-label={'移除登录方式 '+(i+1)}
          onClick={() => change(links.filter((_,j) => i !== j))}><Trash2 size={16}/></button>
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
          <span>{identity(target)}</span><ArrowUpRight size={16}/></button> : <div>待关联</div>}
      </div>
    </div>
  }
  return <section><h3 className="group-title">关联登录</h3><div className="group relations">
    {account.loginLinks.map(l => link('通过 ' + l.provider + ' 登录',accounts.find(a => a.id === l.accountId)))}
    {usedBy.map(a => link('用于登录',a))}
  </div></section>
}

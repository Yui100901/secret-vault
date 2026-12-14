import { ArrowUpRight, Link2, Plus, Trash2 } from 'lucide-react'
import type { Account, LoginLink } from './api'
import { useLanguage, type Messages } from './i18n'
import { AccountPicker } from './AccountPicker'
import { accountName } from './ui'

export function identity(a: Account, t: Messages) {
  return [accountName(a, t), a.username || a.email || a.phone].filter(Boolean).join(' · ')
}

export function LoginEditor({ links, accounts, change }: {
  links: LoginLink[]; accounts: Account[]; change: (links:LoginLink[]) => void
}) {
  const { t } = useLanguage()
  function update(i: number, patch: Partial<LoginLink>) {
    change(links.map((link, j) => j === i ? {...link, ...patch} : link))
  }
  return <section className="stack">
    <div className="row between login-title">
      <h3>{t.thirdParty}</h3>
      <button type="button" onClick={() => change([...links,{provider:'', accountId:null}])}>
        <Plus size={16}/>{t.addLogin}</button>
    </div>
    {!!links.length && <>
      <small>{t.linkInfo}</small>
      <datalist id="providers">{['GitHub','Google','Apple','Microsoft',t.wechat,t.sso].map(p => <option key={p} value={p}/>)}</datalist>
      {links.map((link,i) => <div className="login-editor" key={i}>
        <label>{t.provider}<input list="providers" placeholder={t.providerHint} required value={link.provider}
          ref={input => {
            input?.setCustomValidity(link.provider.trim() ? '' : t.errors.PROVIDER_REQUIRED)
          }}
          onChange={e => update(i,{provider:e.target.value})}/></label>
        <AccountPicker accounts={accounts} provider={link.provider} accountId={link.accountId}
          onSelect={accountId => update(i, {accountId})}/>
        <button type="button" className="icon remove-login" title={t.removeLogin} aria-label={t.removeLogin + ' ' + (i + 1)}
          onClick={() => change(links.filter((_,j) => i !== j))}><Trash2 size={16}/></button>
      </div>)}
    </>}
  </section>
}

export function LoginLinks({ account, accounts, visit }: {
  account: Account; accounts:Account[]; visit:(id:string) => void
}) {
  const { t } = useLanguage()
  const usedBy = accounts.filter(a => a.loginLinks.some(l => l.accountId === account.id))
  if (!account.loginLinks.length && !usedBy.length) return null
  function link(label:string, target?:Account) {
    return <div className="entry-field" key={JSON.stringify([label,target?.id])}>
      <Link2 size={17}/>
      <div className="field-body"><span>{label}</span>
        {target ? <button className="inline-link" onClick={() => visit(target.id)}>
          <span>{identity(target, t)}</span><ArrowUpRight size={16}/></button> : <div>{t.pendingLink}</div>}
      </div>
    </div>
  }
  return <section><h3 className="group-title">{t.linkedLogins}</h3><div className="group relations">
    {account.loginLinks.map(l => link(t.via(l.provider),accounts.find(a => a.id === l.accountId)))}
    {usedBy.map(a => link(t.usedBy,a))}
  </div></section>
}

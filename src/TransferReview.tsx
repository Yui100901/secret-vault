import { useState } from 'react'
import type { Account, ImportPreview } from './api'
import { identity } from './LoginLinks'
import { useLanguage } from './i18n'

export function toggle<T>(all:T[],value:T) {
  return all.includes(value)?all.filter(v=>v!==value):[...all,value]
}

export function ExportScope({accounts,scope,setScope,busy}:{
  accounts:Account[]; scope:string[]; setScope:(ids:string[])=>void;busy:boolean
}) {
  const {t}=useLanguage()
  const [query,search]=useState('')
  const match=query.trim().toLowerCase()
  return <details className="field-card">
    <summary>{t.selectExport} · {t.exportCount(scope.length)}</summary>
    <fieldset disabled={busy} className="stack scope">
      <input type="search" aria-label={t.searchAccounts} placeholder={t.searchHint} value={query}
        onChange={e=>search(e.target.value)}/>
      <div className="row">
        <button type="button" onClick={()=>setScope(accounts.map(a=>a.id))}>{t.chooseAll}</button>
        <button type="button" onClick={()=>setScope([])}>{t.selectNone}</button>
      </div>
      <div className="scope-list">
        {accounts.filter(a=>[a.name,a.phone,a.email,a.username,...a.urls,...a.aliases]
          .some(s=>s.toLowerCase().includes(match))).map(a=>
          <label key={a.id} className="check-line"><input type="checkbox" checked={scope.includes(a.id)}
            onChange={()=>setScope(toggle(scope,a.id))}/>
            <span>{identity(a,t)}<small>{[a.email,a.phone,a.urls[0]].filter(Boolean).join(' · ')}</small></span>
          </label>)}
      </div>
    </fieldset>
  </details>
}

export function ReviewRows({plan,accounts,keep,setKeep,mapping,setMapping,busy}:{
  plan:ImportPreview;accounts:Account[];keep:number[];setKeep:(rows:number[])=>void
  mapping:string[];setMapping:(mapping:string[])=>void;busy:boolean
}) {
  const {t}=useLanguage()
  const labels=[['',t.ignoreColumn],['name',t.accountName],['url',t.website],['username',t.username],
    ['password',t.password],['email',t.email],['phone',t.phone],['note',t.privateNote],['totp',t.totpSecret]]
  if (plan.mapping) return <><p>{t.mapHelp(plan.total)}</p>
    <div className="form-pair">{mapping.map((value,i)=>
      <label key={i}>{t.columnLabel(i+1)}
        <select disabled={busy} value={value} onChange={e=>setMapping(mapping.map((v,j)=>j===i?e.target.value:v))}>
          {labels.map(([key,label])=><option key={key} value={key}>{label}</option>)}
        </select>
      </label>)}</div></>
  const added=plan.added+keep.length
  return <>
    <strong>{t.importEstimate(added,plan.total-added)}</strong>
    {!!plan.issues.length && <><p className="muted">{t.defaultSkip}</p>
      <div className="scope-list">{plan.issues.map(item=>{
        const target=accounts.find(a=>a.id===item.target)
        return <div className="field-card" key={item.row}>
          <strong>{t.sourceRow(item.row)} · {t.reason[item.reason]}</strong>
          {target && <small>{identity(target,t)}</small>}
          {item.earlier && <small>{t.sourceRow(item.earlier)}</small>}
          {(item.reason==='conflict'||item.reason==='sameId') && <label className="check-line">
            <input disabled={busy} type="checkbox" checked={keep.includes(item.row)}
              onChange={()=>setKeep(toggle(keep,item.row))}/>{t.keepBoth}</label>}
        </div>
      })}</div></>}
  </>
}

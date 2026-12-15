import { useState } from 'react'
import type { Account, ImportPreview } from './api'
import { identity } from './LoginLinks'
import { accountHint, accountName, matchesAccount } from './ui'
import { useLanguage } from './i18n'

export function toggle<T>(all:T[],value:T) {
  return all.includes(value)?all.filter(v=>v!==value):[...all,value]
}

// Keep column choices aligned with Columns::parse in vault-core. Empty
// choices deliberately ignore a column and may be repeated.
export function mappingError(mapping:string[]) {
  const fields = mapping.filter(Boolean)
  if (new Set(fields).size !== fields.length) return 'mappingDuplicate'
  if (!fields.some(field => ['username','password','email','phone'].includes(field))) return 'mappingIdentity'
}

export function ExportScope({accounts,scope,setScope,busy}:{
  accounts:Account[]; scope:string[]; setScope:(ids:string[])=>void;busy:boolean
}) {
  const {t}=useLanguage()
  const [query,search]=useState('')
  const match=query.trim().toLowerCase()
  const visible=accounts.filter(a=>matchesAccount(a,match))
  const ids=visible.map(a=>a.id)
  return <details className="field-card">
    <summary>{t.selectExport} · {t.exportCount(scope.length)}</summary>
    <fieldset disabled={busy} className="stack scope">
      <input type="search" aria-label={t.searchAccounts} placeholder={t.searchHint} value={query}
        onChange={e=>search(e.target.value)}/>
      <div className="row">
        <button type="button" disabled={!ids.length} onClick={()=>setScope([...new Set([...scope,...ids])])}>
          {match?t.selectMatches:t.chooseAll}
        </button>
        <button type="button" disabled={!ids.length} onClick={()=>setScope(scope.filter(id=>!ids.includes(id)))}>
          {match?t.clearMatches:t.selectNone}
        </button>
      </div>
      <div className="scope-list">
        {!visible.length && <small>{t.noMatches}</small>}
        {visible.map(a=>
          <label key={a.id} className="check-line"><input type="checkbox" checked={scope.includes(a.id)}
            onChange={()=>setScope(toggle(scope,a.id))}/>
            <span>{accountName(a,t)}<small>{accountHint(a,t,true)}</small></span>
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
  const error=mappingError(mapping)
  if (plan.mapping) return <><p>{t.mapHelp(plan.total)}</p>
    <div className="form-pair">{mapping.map((value,i)=>
      <label key={i}>{t.columnLabel(i+1)}
        <select disabled={busy} value={value} onChange={e=>setMapping(mapping.map((v,j)=>j===i?e.target.value:v))}>
          {labels.map(([key,label])=><option key={key} value={key}>{label}</option>)}
        </select>
      </label>)}</div>
    {error && <p className="warning" role="status">{t[error]}</p>}
  </>
  const added=plan.added+keep.length
  const duplicates=plan.issues.filter(item=>item.reason==='duplicate').length
  const invalid=plan.issues.filter(item=>item.reason==='invalid').length
  const conflicts=plan.issues.length-duplicates-invalid
  return <>
    <strong aria-live="polite">{t.importEstimate(added,plan.total-added)}</strong>
    {!!plan.issues.length && <>
      <small>{t.importBreakdown(plan.total, duplicates, conflicts, invalid)}</small>
      {conflicts>0 && <p className="muted">{t.defaultSkip}</p>}
      <div className="scope-list">{plan.issues.map(item=>{
        const target=accounts.find(a=>a.id===item.target)
        return <div className="field-card" key={item.row} data-reason={item.reason} data-row={item.row}>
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

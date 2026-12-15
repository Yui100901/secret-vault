import { useState, type ClipboardEvent } from 'react'
import { Plus } from 'lucide-react'
import { useLanguage } from './i18n'
import { VaultError, type Account, type Draft } from './api'

// Textarea values normalize CRLF. Remember only the line endings for a full paste.
const endings = new WeakMap<HTMLTextAreaElement, string[]>()
function remember(e: ClipboardEvent<HTMLTextAreaElement>) {
  const box=e.currentTarget
  if (box.selectionStart===0 && box.selectionEnd===box.value.length) {
    const breaks=e.clipboardData.getData('text/plain').match(/\r\n|\r|\n/g)
    if (breaks) queueMicrotask(()=>endings.set(box,breaks))
  }
}
export function exactValue(form: HTMLFormElement, name:string) {
  const input=form.elements.namedItem(name)
  // A disabled replacement is an explicit removal, even if the user typed
  // something before choosing Remove. Keep the draft in the DOM for Undo.
  if (!(input instanceof HTMLTextAreaElement) || input.disabled) return ''
  let i=0
  const original=endings.get(input)
  return input.value.replace(/\n/g,()=>original?.[i++] ?? '\n')
}

export function SecretInput({name,placeholder,disabled}:{name:string;placeholder?:string;disabled?:boolean}) {
  return <textarea rows={1} className="masked-input" autoComplete="off" data-sensitive=""
    name={name} disabled={disabled} placeholder={placeholder} onPaste={remember}
    onInput={e=>{if((e.nativeEvent as InputEvent).inputType!=='insertFromPaste') endings.delete(e.currentTarget)}} />
}

type Row={ id:number; label:string; sensitive:boolean; value:string; remove:boolean }

export function customEdits(form:HTMLFormElement,rows:Row[],account?:Account) {
  const data=new FormData(form)
  const edits:Draft['fieldEdits']=[]
  let shifted=false,verify=false
  for (const r of rows) {
    const prior=account?.fields?.[r.id]
    const label=r.remove?r.label:String(data.get('fieldLabel'+r.id)??'')
    const value=r.remove?'':exactValue(form,'fieldValue'+r.id)
    if (!prior && !label && !value) continue
    if (!r.remove && (!label.trim() || (!value && !prior?.sensitive))) throw new VaultError('INCOMPLETE_KEY')
    if (prior?.sensitive && (shifted || r.remove || label!==prior.label || !r.sensitive || value)) verify=true
    shifted ||= r.remove
    edits.push({label,value,sensitive:r.sensitive,remove:r.remove})
  }
  return {edits,verify}
}

export function useCustomFields(account?:Account) {
  const {t}=useLanguage()
  const [rows,setRows]=useState<Row[]>(()=>account?.fields?.map((f,id)=>({...f,id,remove:false}))??[])
  const [next,setNext]=useState(rows.length)
  function change(row:Row,patch:Partial<Row>) {
    setRows(current=>current.map(f=>f.id===row.id?{...f,...patch}:f))
  }
  const editor=<section className="stack">
    <h3>{t.customFields}</h3>
    {rows.map(row=>{
      const prior=account?.fields?.[row.id]
      const mask=prior?.sensitive||row.sensitive
      return <div key={row.id} className="field-card stack">
        <div className="row between">
          <label className="check-line"><input type="checkbox" disabled={row.remove}
            checked={row.sensitive} onChange={e=>change(row,{sensitive:e.target.checked})}/>{t.confidential}</label>
          <button type="button" onClick={()=>prior?change(row,{remove:!row.remove}):setRows(current=>current.filter(f=>f.id!==row.id))}>
            {row.remove?t.undo:t.delete}</button>
        </div>
        <div className="form-pair">
          <label>{t.fieldLabel}<input name={'fieldLabel'+row.id} disabled={row.remove} defaultValue={row.label}/></label>
          <label>{t.fieldValue}<textarea rows={1} autoComplete="off" disabled={row.remove}
            className={mask?'masked-input':''} data-sensitive={mask?'':undefined}
            placeholder={prior?.sensitive?t.keepSecret:undefined} name={'fieldValue'+row.id}
            defaultValue={row.value} onPaste={remember} onInput={e=>{if((e.nativeEvent as InputEvent).inputType!=='insertFromPaste') endings.delete(e.currentTarget)}}/></label>
        </div>
        {row.remove?<p className="warning">{t.removePending}</p>:prior?.sensitive&&!row.sensitive&&<p className="warning">{t.declassify}</p>}
      </div>
    })}
    <button type="button" className="add-key" onClick={()=>{
      setRows([...rows,{id:next,label:'',value:'',sensitive:true,remove:false}])
      setNext(next+1)
    }}><Plus size={16}/>{t.addField}</button>
  </section>
  return {rows,editor}
}

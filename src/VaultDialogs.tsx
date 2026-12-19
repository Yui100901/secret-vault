import { SecretInput, customEdits, exactValue, useCustomFields } from './FieldEditor'
import { ExportScope, mappingError, ReviewRows } from './TransferReview'
import { useEffect, useRef, useState } from 'react'
import { ArrowDownToLine, ArrowUpFromLine, FileLock2, Plus, X } from 'lucide-react'
import { api, VaultError, type Account, type Draft, type Format, type State, type ImportPreview } from './api'
import { useLanguage } from './i18n'
import { accountName, MasterInput, Modal, Notice, takeValue, useAction } from './ui'

import { LoginEditor, identity } from './LoginLinks'
import { useTotpEditor } from './TotpEditor'
import { useDisclosure } from './useDisclosure'
import { bindAndroidFill, type FillNotice } from './androidAutofill'

type BaseProps = {
  version: string
  cancel: () => void
  commit: (state: State, message: string, select?: string) => void
}

export function ChangeMaster({ version, cancel, lock }: { version:string; cancel: () => void; lock: () => void }) {
  const [review]=useState(version)
  const { t } = useLanguage()
  const { busy, error, run } = useAction()
  return <Modal title={t.changeMaster} onClose={cancel} busy={busy}>
    <form className="dialog-body stack" autoComplete="off" onSubmit={e => {
      e.preventDefault()
      const form = e.currentTarget
      const master = takeValue(form, 'master')
      const password = takeValue(form, 'password')
      const repeat = takeValue(form, 'repeat')
      void run(async () => {
        if (Array.from(password).length < 8) throw new VaultError('SHORT_NEW_MASTER')
        if (password !== repeat) throw new VaultError('NEW_MASTER_MISMATCH')
        await api.changeMaster(review,master, password)
        lock()
      })
    }}>
      <p className="muted">{t.changeHelp}</p>
      <MasterInput initial label={t.currentMaster} />
      <MasterInput first name="password" label={t.newMaster} />
      <MasterInput first name="repeat" label={t.confirmNewMaster} />
      <Notice code={error} />
      <div className="actions">
        <button type="button" onClick={cancel} disabled={busy}>{t.cancel}</button>
        <button className="primary" disabled={busy}>{busy ? t.changing : t.changeLock}</button>
      </div>
    </form>
  </Modal>
}

function lines(value: string): string[] {
  return value.split(/\r?\n/).map(v => v.trim()).filter(Boolean)
}

function makeDraft(form: HTMLFormElement, keyIds: number[]): Draft {
  const data = new FormData(form)
  const get = (key: string) => String(data.get(key) ?? '')
  const keys = keyIds.map(id => ({
    label: get('keyLabel' + id).trim(),
    value: exactValue(form,'keyValue' + id),
  })).filter(k => k.label || k.value)
  if (keys.some(k => !k.label || !k.value)) throw new VaultError('INCOMPLETE_KEY')
  return {
    loginLinks: [], removeBackups: [], removeKeys: [], clear: [], fieldEdits: [],
    name: get('name').trim(),
    aliases: lines(get('aliases')),
    urls: lines(get('urls')),
    username: get('username'),
    email: get('email').trim(),
    phone: get('phone').trim(),
    note: get('note'),
    password: exactValue(form,'password'),
    keys,
    totp: get('totp').trim(),
    backupCodes: lines(get('backupCodes')),
    sensitiveNote: get('sensitiveNote'),
  }
}

export function EditAccount({ version, account, accounts, cancel, commit, picking }: BaseProps & {
  account?: Account; accounts: Account[]; picking: (open:boolean) => void
}) {
  const [review]=useState(version)
  const { t } = useLanguage()
  const custom=useCustomFields(account)
  const [clear,setClear]=useState<string[]>([])
  const [removedKeys,setRemovedKeys]=useState<number[]>([])
  function clearButton(field:string,label:string) {
    const pending=clear.includes(field)
    return <button type="button" className={pending?'':'ghost danger'}
      onClick={()=>setClear(pending?clear.filter(f=>f!==field):[...clear,field])}>
      {pending?t.undoRemove(label):t.removeSaved(label)}</button>
  }
  const [links, setLinks] = useState(account?.loginLinks ?? [])
  const [removed, setRemoved] = useState<number[]>([])
  const [replace, setReplace] = useState(!account?.backupCount)
  const [manage, setManage] = useState(false)
  const preview = useDisclosure()
  const count = account?.backupCount ?? 0
  const clearing = count > 0 && removed.length === count
  async function showCodes(form:HTMLFormElement) {
    if (!account) return
    const request = preview.generation.current
    const result = await api.reveal(account.id,'backupCodes',takeValue(form,'previewMaster'))
    preview.show('backupCodes',result,request)
  }
  const { busy, error, run } = useAction()
  const totp = useTotpEditor({
    version: review, id: account?.id, existing: !!account?.hasTotp, disabled: clear.includes('totp'), busy,
    picking: open => { if (open) preview.clear(); picking(open) },
  })
  const next = useRef(0)
  const [keys, setKeys] = useState<number[]>([])
  const [confirm, setConfirm] = useState(false)
  function discardConfirmation(form: HTMLFormElement) {
    if (!confirm) return
    // Do not reuse a password entered for an earlier version of this draft.
    takeValue(form, 'master')
    setConfirm(false)
  }
  const edit = !!account
  const androidNew = !edit && /Android/i.test(navigator.userAgent)
  const editor = useRef<HTMLFormElement>(null)
  const [fillNotice, setFillNotice] = useState<FillNotice>()
  useEffect(() => {
    if (androidNew && editor.current) return bindAndroidFill(editor.current, accounts, setFillNotice)
  }, [androidNew, accounts])
  const changes = (draft: Draft) => !!account && !!(
    draft.clear.length || draft.removeKeys.length || draft.removeBackups.length || (account.hasPassword && draft.password) || (account.hasTotp && (draft.totp || totp.token)) ||
    (account.hasSensitiveNote && draft.sensitiveNote) || (account.backupCount && draft.backupCodes.length) ||
    (account.keyLabels.length && draft.keys.length)
  )
  return <Modal title={edit ? t.editAccount : t.addAccount} large onClose={cancel} busy={busy || totp.scanning}>
    <form ref={editor} data-new-login={androidNew ? '' : undefined}
      className="stack dialog-body" autoComplete="off" autoCapitalize="none" autoCorrect="off" spellCheck={false}
      onInput={e => {
        if (!(e.target instanceof HTMLInputElement && e.target.name === 'master')) discardConfirmation(e.currentTarget)
      }}
      onClick={e => {
        if (e.target instanceof Element && e.target.closest('button[type=button]')) discardConfirmation(e.currentTarget)
      }}
      onSubmit={e => {
        e.preventDefault()
        if (totp.blocked) return
        const form = e.currentTarget
        void run(async () => {
          const master = takeValue(form, 'master')
          const draft = makeDraft(form, keys)
          draft.loginLinks = links.map(l => ({...l, provider:l.provider.trim()}))
          const seen = new Set<string>()
          for (const link of draft.loginLinks) {
            if (!link.provider) throw new VaultError('PROVIDER_REQUIRED')
            const key = JSON.stringify([link.provider.toLowerCase(), link.accountId])
            if (seen.has(key)) throw new VaultError('DUPLICATE_LOGIN')
            seen.add(key)
          }
          if (replace && count && !draft.backupCodes.length) throw new VaultError('CODES_REQUIRED')
          const {edits,verify}=customEdits(form,custom.rows,account)
          draft.fieldEdits=edits
          draft.clear=clear
          draft.removeKeys=removedKeys
          draft.removeBackups = removed
          preview.clear()
          if ((verify || changes(draft)) && !master) {
            setConfirm(true)
            window.requestAnimationFrame(() => form.querySelector<HTMLInputElement>('[name=master]')?.focus())
            return
          }
          const state = await api.save(review,draft, account?.id, master || undefined, totp.token)
          commit(state, edit ? t.accountUpdated : t.accountAdded, account?.id)
        })
      }}>
      {androidNew && (fillNotice ? <p role="alert" className="warning">{t[fillNotice]}</p> : <small>{t.fillHint}</small>)}
      <label>{t.accountName}<input name="name" data-initial="" data-login={androidNew ? '' : undefined}
        placeholder={t.nameHint} defaultValue={account?.name} /></label>
      <div className="form-pair">
        <label>{t.username}<input name="username" data-login={androidNew ? '' : undefined}
          autoComplete={androidNew ? 'username' : undefined} defaultValue={account?.username} /></label>
        <div><label>{account?.hasPassword ? t.replacePassword : t.password}
          <SecretInput name="password" login={androidNew} disabled={clear.includes('password')} placeholder={account?.hasPassword ? t.keepPassword : t.enterPassword} /></label>
          {account?.hasPassword && clearButton('password',t.password)}</div>
      </div>
      <div className="form-pair">
        <label>{t.email}<input name="email" inputMode="email" defaultValue={account?.email} /></label>
        <label>{t.phone}<input name="phone" inputMode="tel" defaultValue={account?.phone} /></label>
      </div>
      <div className="form-pair">
        <label>{t.website}<textarea name="urls" rows={2} placeholder={t.websiteHint} defaultValue={account?.urls.join('\n')} /></label>
        <label>{t.aliases}<textarea name="aliases" rows={2} placeholder={t.aliasHint} defaultValue={account?.aliases.join('\n')} /></label>
      </div>
      <LoginEditor links={links} accounts={accounts.filter(a => a.id !== account?.id)}
        change={next => { setConfirm(false); setLinks(next) }}/>
      <label>{t.note}<textarea name="note" rows={2} placeholder={t.noteHint} defaultValue={account?.note} /></label>
      <hr />
      <div>
        <h3>{t.keysAndSecrets}</h3>
        <p className="muted">{edit
          ? t.replaceHelp
          : t.secretsHelp}</p>
      </div>
      <div className="stack">
        {account && account.keyLabels.length > 0 && <>
          <h3>{t.existingKeys}</h3>
          {account.keyLabels.map((label,i)=>{
            const pending=removedKeys.includes(i)
            return <div className="row between saved-key" key={i}>
              <span className={pending?'struck':''}>{i+1} · {label}</span>
              <button type="button" disabled={keys.length>0}
                aria-label={pending?t.undoRemove(label+' '+(i+1)):t.removeSaved(label+' '+(i+1))}
                onClick={()=>setRemovedKeys(pending?removedKeys.filter(x=>x!==i):[...removedKeys,i])}>
                {pending?t.undo:t.delete}</button>
            </div>
          })}
          {!!keys.length && <p className="warning">{t.replaceKeys}</p>}
        </>}
        {keys.map((k, i) => <div className="row key-row" key={k}>
          <label>{t.key} {i + 1}<input name={'keyLabel' + k} placeholder={t.keyName} /></label>
          <label>{t.keyValue}<SecretInput name={'keyValue' + k} /></label>
          <button type="button" className="icon" aria-label={t.removeKey + ' ' + (i + 1)}
            onClick={() => setKeys(current => current.filter(id => id !== k))}><X size={16}/></button>
        </div>)}
        <button type="button" className="add-key" disabled={removedKeys.length>0} onClick={() => {
          const id = next.current++
          setKeys(current => [...current, id])
        }}><Plus size={16} />{t.addKey}</button>
      </div>
      {totp.editor}
      {account?.hasTotp && clearButton('totp',t.totpSecret)}
      {count > 0 && <section className="stack backup-editor">
        <div className="row between">
          <h3>{t.backupCount(count)}</h3>
          <button type="button" onClick={() => {
            preview.clear(); setRemoved([]); setManage(false); setReplace(!replace)
          }}>{replace ? t.cancelReplace : t.replaceAll}</button>
        </div>
        {replace ? <p className="warning">{t.replaceWarning}</p> : <>
          <button type="button" onClick={() => {preview.clear(); setManage(!manage)}}>
            {manage ? t.collapseCodes : t.manageCodes}{removed.length ? t.pendingDelete(removed.length) : ''}
          </button>
          {manage && <>
            {preview.view ? <button type="button" onClick={preview.clear}>{t.hideCodes(preview.seconds)}</button>
              : <div className="row">
                <input name="previewMaster" type="password" data-sensitive="" autoComplete="off" aria-label={t.previewMaster}
                  placeholder={t.previewHint} onKeyDown={e => {
                    if (e.key === 'Enter') {
                      e.preventDefault()
                      const form = e.currentTarget.form!
                      void run(() => showCodes(form))
                    }
                  }}/>
                <button type="button" disabled={busy} onClick={e => {
                  const form = e.currentTarget.form!
                  void run(() => showCodes(form))
                }}>{t.viewCodes}</button>
              </div>}
            <ol className="backup-list">
              {Array.from({length:count},(_,i) => <li key={i} className={removed.includes(i) ? 'pending-delete' : ''}>
                <small>{i+1}</small>
                {preview.view ? <span className="revealed" data-secret-output={'backup:'+i}/> : <span className="mask">••••••••</span>}
                {preview.view?.usedBackups.has(i) && <small className="used-code">{t.usedCode}</small>}
                <button type="button" aria-label={removed.includes(i) ? t.undoBackup(i + 1) : t.deleteBackup(i + 1)}
                  onClick={() => setRemoved(r => r.includes(i) ? r.filter(n => n !== i) : [...r,i])}>
                  {removed.includes(i) ? t.undo : t.delete}</button>
              </li>)}
            </ol>
          </>}
          {clearing && <p className="warning">{t.clearWarning}</p>}
        </>}
      </section>}
      {replace && <label>{count ? t.newCodes : t.backupCodes}<textarea name="backupCodes" data-sensitive="" rows={2}
        placeholder={t.codesHint} /></label>}
      <label>{t.privateNote}<textarea name="sensitiveNote" disabled={clear.includes('sensitiveNote')} data-sensitive="" rows={2}
        placeholder={account?.hasSensitiveNote ? t.keepPrivateNote : t.privateHint} /></label>
      {account?.hasSensitiveNote && clearButton('sensitiveNote',t.privateNote)}
      {custom.editor}
      {confirm && <div className="stack callout">
        {(!!clear.length || !!removedKeys.length || custom.rows.some(r=>r.remove)) &&
          <p className="warning">{t.removePending} {[...clear.map(f=>f==='password'?t.password:f==='totp'?t.totpSecret:t.privateNote),
          ...removedKeys.map(i=>account!.keyLabels[i]+' ('+(i+1)+')'),...custom.rows.filter(r=>r.remove).map(r=>r.label)].join(t.separator)}</p>}
        <p>{clearing ? t.verifyClear : t.verifyChanges}</p><MasterInput /></div>}
      <Notice code={totp.token && error === 'EXPIRED' ? 'TOTP_EXPIRED' : error} />
      <div className="actions">
        <button type="button" onClick={cancel} disabled={busy || totp.scanning}>{t.cancel}</button>
        <button className="primary" disabled={busy || totp.blocked}>{busy ? t.saving : confirm ? t.verifySave : t.save}</button>
      </div>
    </form>
  </Modal>
}

export function RemoveAccount({ version, account, accounts, cancel, commit }: BaseProps & { account: Account; accounts: Account[] }) {
  const [review]=useState(version)
  const { t } = useLanguage()
  const affected = accounts.filter(a => a.loginLinks.some(l => l.accountId === account.id))
  const { busy, error, run } = useAction()
  return <Modal title={t.deleteAccount} busy={busy} onClose={cancel}>
    <form className="dialog-body stack" autoComplete="off" onSubmit={e => {
      e.preventDefault()
      const master = takeValue(e.currentTarget, 'master')
      void run(async () => commit(await api.remove(review,account.id, master), t.deleted))
    }}>
      {!!affected.length && <p className="warning">{t.affected(affected.map(a => identity(a, t)).join(t.separator))}</p>}
      <p>{t.confirmDeletion(accountName(account, t))}</p>
      <MasterInput initial />
      <Notice code={error} />
      <div className="actions">
        <button type="button" onClick={cancel} disabled={busy}>{t.cancel}</button>
        <button className="destructive" disabled={busy}>{busy ? t.deleting : t.confirmDelete}</button>
      </div>
    </form>
  </Modal>
}

export function Transfer({ version, accounts, exporting, account, cancel, commit, done, picking }: BaseProps & {
  accounts: Account[]
  exporting: boolean
  account?: Account
  done: (message: string) => void
  picking: (open: boolean) => void
}) {
  const [review]=useState(version)
  const { t } = useLanguage()
  const { busy, error, run } = useAction()
  const [plan,setPlan]=useState<ImportPreview>()
  const [mapping,setMapping]=useState<string[]>([])
  const [keep,setKeep]=useState<number[]>([])
  useEffect(()=>()=>{
    if(plan) void api.dismissImport(plan.token).catch(()=>{})
  },[plan])
  const [scope,setScope]=useState(()=>account?[account.id]:accounts.map(a=>a.id))
  const [format, setFormat] = useState<Format>('encrypted')
  const selected=accounts.filter(a=>scope.includes(a.id))
  const noUrl=selected.filter(a=>!a.urls.length).length
  const noPassword=selected.filter(a=>a.urls.length&&!a.hasPassword).length
  const eligible=selected.length-(format==='csv'?noUrl+noPassword:0)
  const cannotSubmit=exporting ? !eligible : !!plan?.mapping && !!mappingError(mapping)
  const title = plan?t.inspect:exporting ? account ? t.exportCurrent : t.exportAll : t.importAccounts
  return <Modal title={title} busy={busy} onClose={cancel}>
    <form className="dialog-body stack" autoComplete="off" onSubmit={e => {
      e.preventDefault()
      if (cannotSubmit) return
      const form = e.currentTarget
      const password = takeValue(form, 'filePassword')
      const confirmation = takeValue(form, 'repeat')
      const master = takeValue(form, 'master')
      void run(async () => {
        if (exporting && format === 'encrypted' && password !== confirmation) {
          throw new VaultError('BACKUP_MISMATCH')
        }
        picking(true)
        try {
          if (exporting) {
            await api.exportFile(review,format,master,scope,password || undefined)
            done(format === 'encrypted' ? t.exportedBackup : t.exportedPlain)
          } else {
            const result = plan
              ? await api.confirmImport(plan.token,plan.mapping?mapping:null,keep)
              : await api.importFile(review,password || undefined)
            if ('token' in result) {
              setPlan(result)
              setKeep([])
              setMapping(result.mapping??[])
              form.scrollTop=0
            } else commit(result.state, t.imported(result.added, result.skipped))
          }
        } finally {
          picking(false)
        }
      })
    }}>
      {exporting ? <>
        {account && <p>{t.onlyAccount(accountName(account, t))}</p>}
        <label>{t.format}
          <select value={format} onChange={e => setFormat(e.target.value as Format)} disabled={busy}>
            <option value="encrypted">{t.encrypted}</option>
            <option value="json">{t.json}</option>
            <option value="csv">{t.csv}</option>
          </select>
        </label>
        {!account && <ExportScope accounts={accounts} scope={scope} setScope={setScope} busy={busy}/>}
        {format==='csv' && <div className="stack">
          <strong>{t.csvEstimate(eligible,noUrl,noPassword)}</strong><small>{t.csvLimits}</small>
        </div>}
        {!eligible && <p className="warning">{t.checkScope}</p>}
        {format === 'encrypted'
          ? <>
            <p className="muted">{t.backupHelp}</p>
            <MasterInput name="filePassword" label={t.backupPassword} first />
            <MasterInput name="repeat" label={t.confirmBackup} first />
          </>
          : <p className="warning">
            {format === 'csv' && t.csvWarning}
            {t.plaintextWarning}
          </p>}
        <small>{t.newFilename}</small>
        <MasterInput key={JSON.stringify([format,...scope])} label={t.verifyCurrent} />
      </> : plan ? <ReviewRows {...{plan,accounts,keep,setKeep,mapping,setMapping,busy}}/> : <>
        <div className="row"><FileLock2 size={20}/><strong>{t.localOnly}</strong></div>
        <p>{t.formats}</p>
        <label>{t.importPassword}
          <input name="filePassword" data-sensitive="" type="password" autoComplete="off" placeholder={t.importHint} />
        </label>
        <p className="muted">{t.importNote}</p>
      </>}
      <Notice code={error} />
      <div className="actions">
        <button type="button" disabled={busy} onClick={cancel}>{t.cancel}</button>
        <button className="primary" data-review={plan?"yes":undefined} disabled={busy||cannotSubmit}>
          {exporting ? <ArrowDownToLine size={16}/> : <ArrowUpFromLine size={16}/>}
          {busy ? t.working : exporting ? t.verifyExport : plan?.mapping?t.checkMapping:plan?t.confirmImport:t.chooseImport}
        </button>
      </div>
    </form>
  </Modal>
}

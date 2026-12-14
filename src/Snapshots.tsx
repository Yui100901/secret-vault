import { useEffect, useState } from 'react'
import { api, type RestoreReview } from './api'
import { useLanguage } from './i18n'
import { MasterInput, Modal, Notice, takeValue, useAction } from './ui'

type Props = {
  version?: string
  cancel: () => void
  lock: () => void
  picking?: (open: boolean) => void
  saved?: (message: string) => void
}

export function Snapshots({ version, cancel, lock, picking, saved }: Props) {
  const { t } = useLanguage()
  const { busy, error, run } = useAction()
  const [target] = useState(version)
  const [restore, setRestore] = useState(!target)
  const [permit, setPermit] = useState<string>()
  const [plan, setPlan] = useState<RestoreReview>()
  const [confirmed, setConfirmed] = useState(false)
  const protect = !!target && !permit
  const token = plan?.token ?? permit

  useEffect(() => () => {
    if (token) void api.cancelRestore(token).catch(() => {})
  }, [token])

  function withPicker(task: () => Promise<void>) {
    void run(async () => {
      picking?.(true)
      try { await task() } finally { picking?.(false) }
    })
  }

  return <Modal title={restore ? t.restoreStart : t.snapshots} busy={busy} onClose={cancel}>
    <form className="dialog-body stack snapshots" autoComplete="off" onSubmit={e => {
      e.preventDefault()
      if (plan) {
        void run(async () => {
          await api.confirmRestore(plan.token, !target || confirmed)
          lock()
        })
        return
      }
      const master = takeValue(e.currentTarget, 'master')
      withPicker(async () => {
        if (!restore && target) {
          await api.snapshot(target)
          saved?.(t.savedSnapshot)
        } else if (protect && target) {
          setPermit(await api.prepareRestore(target, master))
        } else {
          setPlan(await api.reviewRestore(master, target, permit))
        }
      })
    }}>
      {!restore ? <>
        <p>{t.snapshotHelp}</p>
        <small>{t.newFilename}</small>
        <button type="submit" className="primary" disabled={busy}>{t.saveSnapshot}</button>
        <button type="button" disabled={busy} onClick={() => setRestore(true)}>{t.restoreStart}</button>
      </> : plan ? <>
        <p>{t.restoreCount(plan.accounts)}</p>
        {target && <>
          <p className="warning">{t.restoreWarning}</p>
          <label className="check-line"><input type="checkbox" disabled={busy} checked={confirmed}
            onChange={e => setConfirmed(e.target.checked)} />{t.acceptReplace}</label>
        </>}
      </> : protect ? <>
        <p>{t.beforeRestore}</p>
        <small>{t.snapshotHelp}</small>
        <MasterInput key="current" label={t.currentMaster}/>
      </> : <>
        {target && <strong>{t.protectedCurrent}</strong>}
        <p>{t.snapshotImport}</p>
        <MasterInput key="source" label={t.snapshotMaster}/>
      </>}
      <Notice code={error}/>
      <div className="actions">
        <button type="button" onClick={cancel} disabled={busy}>{t.cancel}</button>
        {restore && <button type="submit" className={plan && target ? 'destructive' : 'primary'}
            disabled={busy || (!!plan && !!target && !confirmed)}>
          {busy ? t.working : plan ? target ? t.replaceVault : t.restoreVault : protect ? t.protectCurrent : t.verifySnapshot}
        </button>}
      </div>
    </form>
  </Modal>
}

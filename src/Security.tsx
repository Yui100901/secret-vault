import { useCallback, useEffect, useId, useRef, useState } from 'react'
import { ChevronRight, Fingerprint, KeyRound, ShieldCheck } from 'lucide-react'
import { api, type BackgroundSettings, type DeviceStatus } from './api'
import { useLanguage, type Messages } from './i18n'
import { MasterInput, Modal, Notice, takeValue, useAction } from './ui'
import { ChangeMaster } from './VaultDialogs'

// Status is informative. Each enrollment, revocation and unlock is authorized
// by the native vault. Android manages retries inside the system prompt.
export function useDeviceStatus() {
  const [device, setDevice] = useState<DeviceStatus | null>()
  const request = useRef(0)
  const refresh = useCallback(async () => {
    const ticket = ++request.current
    const current = await api.deviceStatus().catch(() => null)
    if (ticket === request.current) setDevice(current)
    return current
  }, [])
  useEffect(() => {
    function onVisible() {
      if (!document.hidden) void refresh()
    }
    void refresh()
    document.addEventListener('visibilitychange', onVisible)
    return () => {
      request.current++
      document.removeEventListener('visibilitychange', onVisible)
    }
  }, [refresh])
  return { device, refresh }
}

function deviceName(t: Messages, device: DeviceStatus) {
  if (device.platform === 'windows') return 'Windows Hello'
  if (device.platform === 'macos') return 'Touch ID'
  if (device.platform === 'android') return t.systemBiometric
  return t.deviceUnlock
}

function DeviceNotice({ device, refresh }: {
  device: DeviceStatus | null | undefined
  refresh: () => void
}) {
  const { t } = useLanguage()
  if (device === undefined) return <small>{t.checkingDevice}</small>
  if (device?.availability === 'available') return null
  const help = device?.availability === 'notEnrolled'
    ? t.enrollInSystem(deviceName(t, device))
    : device?.availability === 'unsupported' ? t.deviceUnsupported : t.deviceUnavailable
  return <div className="device-notice">
    <small>{help}</small>
    {device?.availability !== 'unsupported' &&
      <button type="button" className="ghost" onClick={refresh}>{t.retry}</button>}
  </div>
}

type DeviceProps = ReturnType<typeof useDeviceStatus> & { busy: boolean }

export function SetupDevice({ device, refresh, busy, enabled, setEnabled }: DeviceProps & {
  enabled: boolean
  setEnabled: (enabled: boolean) => void
}) {
  const { t } = useLanguage()
  if (device?.availability !== 'available') return <DeviceNotice device={device} refresh={refresh} />
  return <div className="setup-device">
    <label className="check-line">
      <input type="checkbox" checked={enabled} disabled={busy} onChange={e => setEnabled(e.currentTarget.checked)} />
      {t.offerDevice(deviceName(t, device))}
    </label>
    {enabled && <small>{t.setupDeviceHelp}</small>}
  </div>
}

export function UnlockDevice({ device, refresh, busy, unlock }: DeviceProps & { unlock: () => void }) {
  const { t } = useLanguage()
  // The password form is always present, including after device lockout.
  if (device === undefined || (device && !device.enabled)) return null
  if (device?.availability !== 'available') return <DeviceNotice device={device} refresh={refresh} />
  return <div className="device-unlock">
    <button type="button" className="verify-device" disabled={busy} onClick={unlock}>
      <Fingerprint size={19} />{t.useDevice(deviceName(t, device))}
    </button>
    {device.platform === 'android'
      ? <small>{t.androidRetryHelp}</small>
      : device.failures > 0 && <small>{t.deviceFailures(device.failures)}</small>}
  </div>
}

type SettingsProps = { version: string; background: BackgroundSettings; cancel: () => void; lock: () => void }

function BackgroundProtection({ version, background, cancel, lock }: SettingsProps) {
  const { t } = useLanguage()
  const [hidePassword, setHidePassword] = useState(background.hidePassword)
  const [lockSeconds, setLockSeconds] = useState(background.lockSeconds)
  const { busy, error, run } = useAction()
  const hideHelp = useId()
  const lockHelp = useId()
  const changed = hidePassword !== background.hidePassword || lockSeconds !== background.lockSeconds

  return <Modal title={t.backgroundProtection} onClose={cancel} busy={busy}>
    <form className="dialog-body stack security-settings" autoComplete="off" onSubmit={e => {
      e.preventDefault()
      if (!changed || busy) return
      const master = takeValue(e.currentTarget, 'master')
      void run(async () => {
        await api.setBackground(version, master, { hidePassword, lockSeconds })
        lock()
      })
    }}>
      <div className="setup-device">
        <label className="check-line">
          <input type="checkbox" data-initial="" checked={hidePassword} aria-describedby={hideHelp}
            disabled={busy} onChange={e => setHidePassword(e.currentTarget.checked)} />
          {t.hidePasswordOnLeave}
        </label>
        <small id={hideHelp}>{t.hidePasswordHelp}</small>
      </div>
      <div className="stack">
        <label>{t.lockInBackground}
          <select value={lockSeconds} aria-describedby={lockHelp} disabled={busy}
            onChange={e => setLockSeconds(Number(e.currentTarget.value))}>
            {[0, 15, 30, 60, 120, 300].map(seconds =>
              <option key={seconds} value={seconds}>{t.backgroundDelay(seconds)}</option>)}
          </select>
        </label>
        <small id={lockHelp}>{t.backgroundLockHelp}</small>
      </div>
      <MasterInput label={t.currentMaster} />
      <Notice code={error} />
      <div className="actions">
        <button type="button" disabled={busy} onClick={cancel}>{t.cancel}</button>
        <button className="primary" disabled={busy || !changed}>{busy ? t.working : t.saveAndLock}</button>
      </div>
    </form>
  </Modal>
}

export function SecuritySettings({ version, background, cancel, lock, systemDialog }: SettingsProps & {
  systemDialog: (open: boolean) => void
}) {
  const { t } = useLanguage()
  const { device, refresh } = useDeviceStatus()
  const [review] = useState(version)
  const [action, setAction] = useState<'master' | 'background' | 'enable' | 'disable'>()
  const summary = useId()
  const { busy, error, run } = useAction()
  const name = device ? deviceName(t, device) : t.deviceUnlock
  const enable = t.enableDevice(name)
  const disable = t.disableDevice(name)

  if (action === 'master') return <ChangeMaster version={review} cancel={cancel} lock={lock} />
  if (action === 'background') {
    return <BackgroundProtection version={review} background={background} cancel={cancel} lock={lock} />
  }
  if (action) {
    const enabling = action === 'enable'
    const notice = error === 'UNSUPPORTED' ? 'DEVICE_UNAVAILABLE'
      : enabling && error === 'AUTH' ? 'DEVICE_SETUP' : error
    return <Modal key={action} title={enabling ? enable : disable} onClose={cancel} busy={busy}>
      <form className="dialog-body stack security-settings" autoComplete="off" onSubmit={e => {
        e.preventDefault()
        const master = takeValue(e.currentTarget, 'master')
        void run(async () => {
          if (enabling) {
            systemDialog(true)
            try { await api.enableDevice(review, master) } finally { systemDialog(false) }
          } else await api.disableDevice(review, master)
          lock()
        })
      }}>
        <p>{enabling ? t.enrollHelp(name) : t.disableHelp(name)}</p>
        <MasterInput initial label={t.currentMaster} />
        <Notice code={notice} />
        <div className="actions">
          <button type="button" onClick={cancel} disabled={busy}>{t.cancel}</button>
          <button className="primary" disabled={busy}>{busy ? t.working : t.confirmLock}</button>
        </div>
      </form>
    </Modal>
  }
  return <Modal title={t.securitySettings} onClose={cancel}>
    <div className="dialog-body stack security-settings">
      <button className="security-method" aria-label={t.changeMaster} onClick={() => setAction('master')}>
        <KeyRound size={20} />
        <span><strong>{t.master}</strong><small>{t.changeMaster}</small></span>
        <ChevronRight size={17} />
      </button>
      <button className="security-method" aria-label={t.backgroundProtection} aria-describedby={summary}
        onClick={() => setAction('background')}>
        <ShieldCheck size={20} />
        <span>
          <strong>{t.backgroundProtection}</strong>
          <small id={summary}>{t.backgroundSummary(background.hidePassword,
            background.lockSeconds ? t.backgroundDelay(background.lockSeconds) : null)}</small>
        </span>
        <ChevronRight size={17} />
      </button>
      <section className="stack">
        <div className="row">
          <Fingerprint size={20} />
          <h3>{name}</h3>
          {device && <span className={device.enabled ? 'device-enabled' : 'muted'}>
            {device.enabled ? t.deviceOn : t.deviceOff}
          </span>}
        </div>
        <DeviceNotice device={device} refresh={refresh} />
        <small>{t.deviceHelp}</small>
        {device?.enabled
          ? <button onClick={() => setAction('disable')}>{disable}</button>
          : device?.availability === 'available' && <button onClick={() => setAction('enable')}>{enable}</button>}
      </section>
    </div>
  </Modal>
}

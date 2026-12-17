import { useCallback, useEffect, useRef, useState } from 'react'
import { ChevronRight, Fingerprint, KeyRound } from 'lucide-react'
import { api, type DeviceStatus } from './api'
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

type SettingsProps = { version: string; cancel: () => void; lock: () => void }

export function SecuritySettings({ version, cancel, lock }: SettingsProps) {
  const { t } = useLanguage()
  const { device, refresh } = useDeviceStatus()
  const [review] = useState(version)
  const [action, setAction] = useState<'master' | 'enable' | 'disable'>()
  const { busy, error, run } = useAction()
  const name = device ? deviceName(t, device) : t.deviceUnlock
  const enable = t.enableDevice(name)
  const disable = t.disableDevice(name)

  if (action === 'master') return <ChangeMaster version={review} cancel={cancel} lock={lock} />
  if (action) {
    const enabling = action === 'enable'
    const notice = error === 'UNSUPPORTED' ? 'DEVICE_UNAVAILABLE'
      : enabling && error === 'AUTH' ? 'DEVICE_SETUP' : error
    return <Modal key={action} title={enabling ? enable : disable} onClose={cancel} busy={busy}>
      <form className="dialog-body stack security-settings" autoComplete="off" onSubmit={e => {
        e.preventDefault()
        const master = takeValue(e.currentTarget, 'master')
        void run(async () => {
          if (enabling) await api.enableDevice(review, master)
          else await api.disableDevice(review, master)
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

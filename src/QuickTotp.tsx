import { useEffect, useRef, useState } from 'react'
import { ScanQrCode } from 'lucide-react'
import { api, errorCode, type Draft, type State } from './api'
import { useLanguage } from './i18n'
import { quickTotp } from './i18n/quickTotp'
import { scanDesktopCamera } from './desktopCamera'
import { useTotpEditor } from './TotpEditor'
import { Modal, Notice, useAction } from './ui'
import './quickTotp.css'

export function QuickTotpButton({ disabled, onClick }: { disabled: boolean; onClick: () => void }) {
  const { locale } = useLanguage()
  const copy = quickTotp[locale]
  const label = copy.title + ' (TOTP / 2FA / MFA)'
  return <button className="quick-totp-button" aria-label={label} title={label} type="button"
    disabled={disabled} onClick={onClick}><ScanQrCode size={17} />{copy.shortcut}</button>
}

function codeOnly(name: string, totp: string): Draft {
  return {
    name, totp, aliases: [], urls: [], username: '', password: '', email: '', phone: '',
    note: '', sensitiveNote: '', keys: [], backupCodes: [], loginLinks: [],
    fieldEdits: [], clear: [], removeKeys: [], removeBackups: [],
  }
}

type Props = {
  version: string
  cancel: () => void
  commit: (state: State, message: string) => void
  picking: (open: boolean) => void
}

export function QuickTotp({ version, cancel, commit, picking }: Props) {
  const { t, locale } = useLanguage()
  const copy = quickTotp[locale]
  const [baseVersion] = useState(version)
  const [customName, setCustomName] = useState<string>()
  const [capturing, setCapturing] = useState(false)
  const [expired, setExpired] = useState(false)
  const nameField = useRef<HTMLInputElement>(null)
  const preview = useRef<HTMLVideoElement>(null)
  const capture = useRef<AbortController | null>(null)
  const { busy, error, run } = useAction()
  const native = /Android/i.test(navigator.userAgent)
  useEffect(() => () => capture.current?.abort(), [])

  const setup = useTotpEditor({
    version: baseVersion, existing: false, disabled: false, busy, picking,
    camera: {
      native, label: copy.scan, ...copy,
      async capture() {
        if (native) return api.scanCamera(baseVersion)
        const controller = new AbortController()
        capture.current = controller
        setCapturing(true)
        try {
          return await scanDesktopCamera(preview.current!, baseVersion, controller.signal)
        } finally {
          capture.current = null
          setCapturing(false)
        }
      },
    },
  })
  const { review, token } = setup
  // Labels come only from the validated public review. Preserve an explicit
  // user edit (including clearing the field) across further input changes.
  const suggestion = [...new Set([review?.issuer, review?.account].filter(Boolean))].join(' · ')
  const name = customName ?? suggestion
  useEffect(() => {
    setExpired(false)
    if (token) {
      nameField.current?.focus()
      nameField.current?.select()
    }
  }, [token])
  const ready = !!review && !!name.trim() && !busy && !setup.blocked && !expired
  return <Modal title={copy.title} onClose={cancel} busy={busy || (setup.scanning && !capturing)}>
    <div className="quick-totp">
      <section className="dialog-body stack" hidden={!capturing}>
        <video ref={preview} muted playsInline aria-label={copy.scan}/>
        <p className="muted" role="status">{copy.aiming}</p>
        <button type="button" onClick={() => capture.current?.abort()}>{copy.stop}</button>
      </section>
      <form className="dialog-body stack" hidden={capturing} autoComplete="off"
        autoCapitalize="none" autoCorrect="off" spellCheck={false} onSubmit={event => {
          event.preventDefault()
          if (!ready) return
          const form = event.currentTarget
          void run(async () => {
            const secret = token ? '' : form.querySelector<HTMLInputElement>('[name=totp]')!.value.trim()
            if (!token && !secret) return
            try {
              const state = await api.save(baseVersion, codeOnly(name.trim(), secret), undefined, undefined, token)
              commit(state, t.accountAdded)
            } catch (e) {
              if (!token || errorCode(e) !== 'EXPIRED') throw e
              setExpired(true)
            }
          })
        }}>
        {!token && <div className="quick-help">
          <strong>TOTP · 2FA · MFA</strong>
          <p className="muted">{copy.help}</p>
        </div>}
        {setup.editor}
        <label>{t.accountName}
          <input ref={nameField} name="name" required placeholder={copy.name}
            value={name} onChange={event => setCustomName(event.target.value)} disabled={busy || setup.scanning}/>
        </label>
        <Notice code={expired ? 'TOTP_EXPIRED' : error}/>
        <div className="actions">
          <button type="button" disabled={busy || setup.scanning} onClick={cancel}>{t.cancel}</button>
          <button type="submit" className="primary" disabled={!ready}>{busy ? t.working : t.save}</button>
        </div>
      </form>
    </div>
  </Modal>
}

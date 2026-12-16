import { useEffect, useRef, useState } from 'react'
import { Camera, ScanQrCode } from 'lucide-react'
import { api, errorCode, type ErrorCode, type TotpReview } from './api'
import { useLanguage } from './i18n'
import { Notice } from './ui'

type Props = {
  version: string
  id?: string
  existing: boolean
  disabled: boolean
  busy: boolean
  picking: (open: boolean) => void
  camera?: {
    native: boolean
    label: string
    capture: () => Promise<TotpReview>
    invalid: string
    unavailable: string
    timeout: string
  }
}

function discard(token?: string | null) {
  if (token) void api.dismissTotp(token).catch(() => {})
}

export function useTotpEditor({ version, id, existing, disabled, busy, picking, camera }: Props) {
  const { t } = useLanguage()
  const input = useRef<HTMLInputElement>(null)
  const timer = useRef<number | undefined>(undefined)
  const serial = useRef(0)
  const [review, setReview] = useState<TotpReview>()
  const [error, setError] = useState<ErrorCode>()
  const [cameraError, setCameraError] = useState<string>()
  const [invalid, setInvalid] = useState(false)
  const [checking, setChecking] = useState(false)
  const [scanning, setScanning] = useState(false)
  const reading = useRef(false)
  const token = review?.token

  useEffect(() => () => discard(token), [token])
  useEffect(() => {
    function blur() {
      // The QR picker itself blurs the window. Only manual input is
      // cleared on ordinary blur, in sync with the other draft fields.
      if (reading.current || token) return
      ++serial.current
      window.clearTimeout(timer.current)
      setReview(undefined)
      setInvalid(false)
      setError(undefined)
      setChecking(false)
    }
    window.addEventListener('blur', blur)
    return () => window.removeEventListener('blur', blur)
  }, [token])
  useEffect(() => () => {
    ++serial.current
    window.clearTimeout(timer.current)
  }, [])

  function inspect() {
    const request = ++serial.current
    window.clearTimeout(timer.current)
    setReview(undefined)
    setError(undefined)
    setCameraError(undefined)
    setInvalid(false)
    const hasValue = !!input.current?.value.trim()
    setChecking(hasValue)
    if (!hasValue) return
    // Read at dispatch time. Do not put seeds into React state.
    timer.current = window.setTimeout(async () => {
      const text = input.current?.value.trim()
      if (!text || request !== serial.current) return
      try {
        const result = await api.reviewTotp(text, id)
        if (request === serial.current) setReview(result)
      } catch (e) {
        const code = errorCode(e)
        if (request === serial.current) {
          setInvalid(true)
          setError(code === 'INVALID' ? 'TOTP_INVALID' : code)
        }
      } finally {
        if (request === serial.current) setChecking(false)
      }
    }, 220)
  }

  async function scan(live = false) {
    if (reading.current || !input.current) return
    const source = live ? camera : undefined
    const native = !source || source.native
    reading.current = true
    const request = ++serial.current
    window.clearTimeout(timer.current)
    setChecking(false)
    setScanning(true)
    setError(undefined)
    setCameraError(undefined)
    if (native) picking(true)
    try {
      const next = source ? await source.capture() : await api.scanTotp(version, id)
      if (request !== serial.current || !input.current || document.hidden) {
        discard(next.token)
        return
      }
      setInvalid(false)
      input.current.value = ''
      setReview(next)
    } catch (e) {
      // A permission prompt can blur the desktop WebView and clear the
      // manual input. Keep an existing review only if its input survived.
      if (!native && !input.current?.value.trim()) {
        setInvalid(false)
        setReview(undefined)
      }
      const code = errorCode(e)
      if (request === serial.current && code !== 'CANCELLED') {
        if (source && code === 'INVALID') setCameraError(source.invalid)
        else if (source && code === 'EXPIRED') setCameraError(source.timeout)
        else if (source && (code === 'UNSUPPORTED' || code === 'FAILED')) setCameraError(source.unavailable)
        else setError(code === 'INVALID' ? 'TOTP_IMAGE' : code)
      }
    } finally {
      reading.current = false
      if (request === serial.current) {
        setScanning(false)
        if (native) picking(false)
      }
    }
  }

  const editor = <section className="totp-editor stack">
    <label hidden={!!camera && !!token}>{t.totpSecret}
      <input type="password" ref={input} name="totp" autoComplete="off" data-sensitive="" data-initial={camera ? '' : undefined}
        disabled={disabled || busy || scanning || !!token} onInput={inspect}
        placeholder={token ? '••••••••' : existing ? t.keepSecret : t.totpHint} />
    </label>
    {!disabled && <>
      {token ? <button type="button" disabled={busy} onClick={() => {
        setReview(undefined)
        window.requestAnimationFrame(() => input.current?.focus())
      }}>{t.discardQr}</button> : <>
        {camera && <button className="camera-trigger" type="button" disabled={busy || scanning || checking}
          onClick={() => void scan(true)}><Camera size={17}/>{camera.label}</button>}
        <button type="button" disabled={busy || scanning || checking} onClick={() => void scan()}>
          <ScanQrCode size={17}/>{scanning ? t.working : t.importQr}
        </button>
      </>}
      <small>{token ? t.pendingQr : t.qrHelp}</small>
      {review && <div className="callout" role="status">
        {review.issuer && <p>{t.provider}　<bdi>{review.issuer}</bdi></p>}
        {review.account && <p>{t.totpAccount}　<bdi>{review.account}</bdi></p>}
        <strong>{t.totpParams(review.algorithm, review.digits, review.period)}</strong>
      </div>}
      {cameraError ? <div className="error" role="alert">{cameraError}</div> :
        <Notice code={error ?? (invalid ? 'TOTP_INVALID' : undefined)}/>}
    </>}
  </section>
  return { editor, review, token: disabled ? undefined : token ?? undefined, scanning,
    blocked: scanning || (!disabled && (checking || invalid)) }
}

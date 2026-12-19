import { useLayoutEffect, type RefObject } from 'react'
import { api } from './api'
import { clearSensitiveInputs } from './ui'

const IDLE_MS = 5 * 60 * 1000

// UI deadlines also work when the WebView suspends timers. The native
// lifecycle has its own clock and must still confirm the session on return.
function elapsed() {
  const wall = Date.now()
  const monotonic = performance.now()
  return () => Math.max(Date.now() - wall, performance.now() - monotonic)
}

export function useVaultLifecycle(
  lock: () => void,
  lockSeconds: number,
  picking: RefObject<boolean>,
  pickingQr: RefObject<boolean>,
  setObscured: (hidden: boolean) => void,
) {
  useLayoutEffect(() => {
    let live = true
    let inactive = elapsed()
    let lastTouch = performance.now()
    let away: ReturnType<typeof elapsed> | undefined
    let timeout: number | undefined
    let revision = 0
    let checking = false
    const delay = lockSeconds * 1000
    function expired() {
      return inactive() >= IDLE_MS || (away !== undefined && away() >= delay)
    }
    function activity(event: Event) {
      if (!event.isTrusted || document.hidden || picking.current || away || checking) return
      if (expired()) { lock(); return }
      inactive = elapsed()
      // Coalesce bursts, never send timer-driven touches or touch on resume.
      if (performance.now() - lastTouch >= 1000) {
        lastTouch = performance.now()
        void api.touch().catch(() => { if (live) lock() })
      }
    }
    function leave() {
      // Wry pauses (and hides) the WebView even for a translucent Android
      // picker. Only that acknowledged request is covered by the native
      // mask and its stop, screen-off and 90-second lock handlers.
      if (document.querySelector('dialog[open] form[data-new-login][data-filling]')) return
      // The WebView can blur just before the native picker notification.
      // A masked draft is needed to detect conflicts, even in that order.
      if (!document.hidden && document.activeElement?.matches('form[data-new-login] input[data-login]')) return
      if (!pickingQr.current) clearSensitiveInputs()
      if (picking.current) {
        if (document.hidden) setObscured(true)
        return
      }
      // Android may blur for a permission sheet. The activity handles pause
      // natively, and actual WebView hiding starts the UI deadline.
      if (!document.hidden && /Android/i.test(navigator.userAgent)) return
      revision++
      checking = false
      // A desktop window can remain visible beside another app. Leave the
      // password visibility choice to the grant, and cover hidden pages.
      if (document.hidden) setObscured(true)
      if (away) return
      away = elapsed()
      if (expired()) { lock(); return }
      timeout = window.setTimeout(lock, delay)
    }
    function resume() {
      if (document.hidden) return
      if (expired()) { lock(); return }
      if (checking) return
      if (!away) {
        if (!pickingQr.current) setObscured(false)
        return
      }
      // Stop at the actual return, even when the native response is slow.
      // Keep a hidden page covered and ignore duplicate focus notifications.
      window.clearTimeout(timeout)
      away = undefined
      checking = true
      const request = revision
      void api.status().then(status => {
        if (!live || request !== revision || document.hidden) return
        checking = false
        if (status !== 'open' || expired()) { lock(); return }
        if (!pickingQr.current) setObscured(false)
      }).catch(() => { if (live && request === revision) lock() })
    }
    function visibility() { if (document.hidden) leave(); else resume() }
    const events = ['pointerdown', 'keydown', 'wheel', 'touchstart'] as const
    for (const event of events) window.addEventListener(event, activity, { capture: true, passive: true })
    document.addEventListener('visibilitychange', visibility, true)
    window.addEventListener('vault-locked', lock)
    window.addEventListener('blur', leave)
    window.addEventListener('focus', resume)
    const timer = window.setInterval(() => { if (expired()) lock() }, 1000)
    if (document.hidden) leave()
    return () => {
      live = false
      window.clearTimeout(timeout)
      window.clearInterval(timer)
      for (const event of events) window.removeEventListener(event, activity, true)
      document.removeEventListener('visibilitychange', visibility, true)
      window.removeEventListener('vault-locked', lock)
      window.removeEventListener('blur', leave)
      window.removeEventListener('focus', resume)
    }
  }, [lock, lockSeconds, picking, pickingQr, setObscured])
}

import { useCallback, useLayoutEffect, useRef, useState } from 'react'
import { api, type Grant } from './api'

// Never keep the field values in React state or render snapshots. The component
// owns the text nodes only until the native grant expires or the detail unmounts.
export function useDisclosure(hidePassword = true) {
  const [view, setView] = useState<{field: string; token: string; expiresAt: number; usedBackups: Set<number>}>()
  const [seconds, setSeconds] = useState(0)
  const generation = useRef(0)
  const retainedPassword = useRef(false)
  const pending = useRef<Grant['values']>([])
  const clear = useCallback(() => {
    generation.current++
    pending.current = []
    void api.conceal().catch(() => {})
    setView(undefined)
  }, [])
  useLayoutEffect(() => {
    function leave() {
      if (!retainedPassword.current) { clear(); return }
      // Invalidate in-flight callbacks even when retaining the displayed grant.
      generation.current++
    }
    function visibility() { if (document.hidden) leave() }
    window.addEventListener('blur', leave)
    document.addEventListener('visibilitychange', visibility)
    return () => {
      generation.current++
      pending.current = []
      window.removeEventListener('blur', leave)
      document.removeEventListener('visibilitychange', visibility)
      void api.conceal().catch(() => {})
    }
  }, [clear])
  useLayoutEffect(() => {
    if (!view) return
    const ttl = view.field === 'all' ? 120_000 : 15_000
    const remaining = view.expiresAt - Date.now()
    // A backwards wall-clock jump during verification can inflate the TTL.
    if (!(remaining > 0 && remaining <= ttl)) {
      clear()
      return
    }
    const nodes = Array.from(document.querySelectorAll<HTMLElement>('[data-secret-output]'))
    const values = new Map(pending.current)
    pending.current = []
    for (const node of nodes) node.textContent = values.get(node.dataset.secretOutput!) ?? ''
    values.clear()
    retainedPassword.current = !hidePassword && view.field === 'password'
    const deadline = performance.now() + remaining
    let timer: number
    function tick() {
      const left = Math.min(deadline - performance.now(), view!.expiresAt - Date.now())
      if (left <= 0) {
        for (const node of nodes) node.textContent = ''
        clear()
        return
      }
      setSeconds(Math.ceil(left / 1000))
      timer = window.setTimeout(tick, Math.min(left, 250))
    }
    function recheck() {
      if (!document.hidden) {
        window.clearTimeout(timer)
        tick()
      }
    }
    tick()
    document.addEventListener('visibilitychange', recheck)
    window.addEventListener('focus', recheck)
    return () => {
      retainedPassword.current = false
      window.removeEventListener('focus', recheck)
      document.removeEventListener('visibilitychange', recheck)
      window.clearTimeout(timer)
      for (const node of nodes) node.textContent = ''
    }
  }, [view, clear, hidePassword])
  function show(field: string, result: Grant, request: number) {
    if (request !== generation.current || document.hidden || result.expiresAt <= Date.now()) {
      result.values.length = 0
      return
    }
    pending.current = result.values
    setView({field, token: result.token, expiresAt: result.expiresAt, usedBackups: new Set(result.usedBackups)})
  }
  return {view, seconds, generation, clear, show}
}

import type { Account } from './api'

export type FillNotice = 'fillConflict' | 'fillIncomplete'

interface Selection {
  ticket: number
  name: string
  username: string
  hadPassword: boolean
  returned: boolean
  fields: Set<HTMLInputElement>
}

// This listener lives only as long as the Android new-account editor. Android
// delivers the values to the HTML controls, not through a Javascript bridge.
export function bindAndroidFill(form: HTMLFormElement, accounts: Account[],
                                notify: (message?: FillNotice) => void) {
  const input = (field: string) => form.querySelector<HTMLInputElement>('input[name=' + field + ']')!
  const name = input('name')
  const user = input('username')
  const password = input('password')
  let choice: Selection | undefined
  let timer: number | undefined

  function reset() {
    choice = undefined
    window.clearTimeout(timer)
    delete form.dataset.filling
  }
  function current() {
    return form.isConnected && !document.hidden && form.closest('dialog[open]') &&
      password?.isConnected && !form.querySelector('button.primary:disabled')
  }
  function begin(event: Event) {
    const ticket = (event as CustomEvent).detail
    if (!current() || !Number.isSafeInteger(ticket) ||
        ![name, user, password].some(field => field === document.activeElement)) return
    reset()
    choice = {
      ticket, name: name.value, username: user.value, hadPassword: !!password.value,
      returned: false, fields: new Set(),
    }
    form.dataset.filling = ''
    event.preventDefault() // acknowledge this exact editor to the native host
  }

  function finish() {
    const result = choice
    reset()
    if (!result?.returned || !current() || !result.fields.size) return
    const filledName = result.fields.has(name)
    const filledLogin = result.fields.has(user)
    // Some WebViews put the login in the first focused text field, even
    // with an explicit username hint on the next field.
    const login = filledLogin ? user.value : filledName ? name.value : ''
    const ambiguous = filledName && filledLogin && name.value !== login && name.value !== result.name
    if (filledName) name.value = result.name
    if (login) user.value = login
    if (!login.trim() || !result.fields.has(password) || !password.value) {
      notify('fillIncomplete')
      return
    }
    const identity = login.trim().toLowerCase()
    const duplicate = accounts.some(a =>
      [a.username, a.email, a.phone].some(value => value.trim().toLowerCase() === identity))
    if (ambiguous || duplicate || result.hadPassword || (result.username && result.username !== login)) {
      notify('fillConflict')
      return
    }
    notify()
    // Reuse normal form validation, the in-flight guard and versioned save.
    form.requestSubmit()
  }
  function schedule() {
    // WebView.onResume and the host's return event can reach the page
    // in either order. Start the fill window only once both have arrived.
    if (!choice?.returned || document.hidden) return
    delete form.dataset.filling
    const fields = choice.fields
    window.clearTimeout(timer)
    timer = window.setTimeout(finish,
      fields.has(password) && (fields.has(user) || fields.has(name)) ? 100 : 1200)
  }
  function returned(event: Event) {
    if (!choice || choice.returned || (event as CustomEvent).detail !== choice.ticket) return
    choice.returned = true
    schedule()
  }
  function filled(event: Event) {
    if (!choice || !event.isTrusted) return
    const field = event.target
    if (!(field instanceof HTMLInputElement) || ![name, user, password].includes(field)) return
    // Chromium also emits key events for a system fill. A real keystroke
    // or an IME edit clears the browser's autofill state on the control.
    if (!field.matches(':-webkit-autofill')) { reset(); return }
    choice.fields.add(field)
    schedule()
  }
  function visibility() {
    if (form.dataset.filling !== undefined) schedule()
    else if (document.hidden) reset() // a new departure cancels any late input
  }
  document.addEventListener('vault-fill-start', begin)
  document.addEventListener('vault-fill-return', returned)
  document.addEventListener('visibilitychange', visibility)
  form.addEventListener('input', filled)
  // Never join a manual edit to a late or cancelled picker response.
  const cancel = ['pointerdown', 'paste', 'submit'] as const
  for (const event of cancel) form.addEventListener(event, reset, true)
  return () => {
    reset()
    document.removeEventListener('vault-fill-start', begin)
    document.removeEventListener('vault-fill-return', returned)
    document.removeEventListener('visibilitychange', visibility)
    form.removeEventListener('input', filled)
    for (const event of cancel) form.removeEventListener(event, reset, true)
  }
}

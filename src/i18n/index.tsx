import { createContext, useContext, useLayoutEffect, useState, type ReactNode } from 'react'
import { Languages } from 'lucide-react'
import { zhCN, type Messages } from './zh-CN'
import { en } from './en'

export type { Messages }
const catalogs = { 'zh-CN': zhCN, en }
type Locale = keyof typeof catalogs
const preference = 'secret-vault.locale'

function readLocale(): Locale {
  try {
    if (localStorage.getItem(preference) === 'en') return 'en'
  } catch {
    // Storage can be disabled in the host WebView.
  }
  return 'zh-CN'
}

const Language = createContext<{
  locale: Locale
  t: Messages
  setLocale: (locale: Locale) => void
} | null>(null)

export function LanguageProvider({ children }: { children: ReactNode }) {
  const [locale, update] = useState(readLocale)
  useLayoutEffect(() => {
    document.documentElement.lang = locale
  }, [locale])

  function setLocale(next: Locale) {
    update(next)
    try {
      localStorage.setItem(preference, next)
    } catch {
      // Keep the selection for this session even when storage is unavailable.
    }
  }
  return <Language.Provider value={{ locale, t: catalogs[locale], setLocale }}>
    {children}
  </Language.Provider>
}

export function useLanguage() {
  const language = useContext(Language)
  if (!language) throw new Error('Missing LanguageProvider')
  return language
}

export function LanguageSwitch({ onSwitch }: { onSwitch?: () => void }) {
  const { locale, setLocale } = useLanguage()
  const next = locale === 'en' ? 'zh-CN' : 'en'
  const target = catalogs[next]
  return <button type="button" className="ghost language-switch" lang={next}
    title={target.switchTo} aria-label={target.switchTo} onClick={() => {
      onSwitch?.()
      setLocale(next)
    }}>
    <Languages size={18}/><span>{target.languageName}</span>
  </button>
}

import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
import './index.css'
import i18n, { i18nReady } from '@/i18n'
import App from './App'
import { ErrorBoundary } from './components/ui/ErrorBoundary'
import { initPwaListeners } from '@/lib/pwa'
import { primeSessionRestore } from '@/api/client'
import { prefetchInitialRoute } from '@/lib/routePrefetch'
import { preloadServerErrorMap } from '@/lib/serverErrorTranslator'
import {
  FESTIVE_STORAGE_KEY,
  getMetaThemeColor,
  isFestiveThemeMode,
  resolveFestiveTheme,
} from '@/lib/festiveThemes'

// Apply stored theme before first paint (CSP forbids inline scripts in index.html).
try {
  const mode = localStorage.getItem('payroll-appearance')
  const prefersDark =
    typeof window !== 'undefined' &&
    typeof window.matchMedia === 'function' &&
    window.matchMedia('(prefers-color-scheme: dark)').matches
  const isDark = mode === 'dark' || (mode !== 'light' && prefersDark)
  if (isDark) {
    document.documentElement.classList.add('dark')
  }
  const storedFestive = localStorage.getItem(FESTIVE_STORAGE_KEY)
  const resolvedFestive = isFestiveThemeMode(storedFestive)
    ? resolveFestiveTheme(storedFestive)
    : 'none'
  if (resolvedFestive !== 'none') {
    document.documentElement.setAttribute('data-festive-theme', resolvedFestive)
  }
  document
    .querySelector('meta[name="theme-color"]')
    ?.setAttribute('content', getMetaThemeColor(isDark ? 'dark' : 'light', resolvedFestive))
} catch {
  // Ignore storage access errors.
}

initPwaListeners()
prefetchInitialRoute()
primeSessionRestore()

// Wait for the single detected locale chunk before initial mount so the first
// paint shows localized copy without preloading all four language bundles.
void i18nReady.finally(() => {
  // Outermost boundary: catches provider- and router-level throws that no
  // boundary inside App can see. The one around the routes is what keeps the
  // shell alive when a single page fails; this one is the last resort.
  createRoot(document.getElementById('root')!).render(
    <StrictMode>
      <ErrorBoundary>
        <App />
      </ErrorBoundary>
    </StrictMode>,
  )

  if ((i18n.resolvedLanguage ?? i18n.language) !== 'en') {
    const idleCb = (
      window as Window & { requestIdleCallback?: (cb: () => void, opts?: { timeout: number }) => number }
    ).requestIdleCallback
    if (typeof idleCb === 'function') {
      idleCb(() => void preloadServerErrorMap(), { timeout: 2000 })
    } else {
      window.setTimeout(() => void preloadServerErrorMap(), 1500)
    }
  }
})

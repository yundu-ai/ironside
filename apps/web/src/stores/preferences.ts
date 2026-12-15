import { create } from "zustand"
import { createJSONStorage, persist } from "zustand/middleware"

import { i18next, nextLocale, parseLocale, type Locale } from "@/lib/i18n"

export type ThemePreference = "system" | "light" | "dark"
export type ResolvedTheme = "light" | "dark"

export const PREFERENCES_STORAGE_KEY = "ironside-preferences"
export const THEME_COLOR_DARK = "#18191b"
export const THEME_COLOR_LIGHT = "#f4f5f7"

export function parseThemePreference(raw: string | null | undefined): ThemePreference {
  if (raw === "light" || raw === "dark" || raw === "system") {
    return raw
  }
  return "system"
}

export function resolveTheme(pref: ThemePreference, systemPrefersDark: boolean): ResolvedTheme {
  if (pref === "light" || pref === "dark") {
    return pref
  }
  return systemPrefersDark ? "dark" : "light"
}

export function nextQuickTheme(resolved: ResolvedTheme): ResolvedTheme {
  return resolved === "dark" ? "light" : "dark"
}

export function readSystemPrefersDark(): boolean {
  if (typeof window === "undefined" || typeof window.matchMedia !== "function") {
    return true
  }
  return window.matchMedia("(prefers-color-scheme: dark)").matches
}

export function applyThemeToDom(theme: ThemePreference, systemDark: boolean): void {
  if (typeof document === "undefined") return
  const root = document.documentElement
  if (theme === "system") {
    root.removeAttribute("data-theme")
  } else {
    root.setAttribute("data-theme", theme)
  }
  const resolved = resolveTheme(theme, systemDark)
  const meta = document.querySelector<HTMLMetaElement>('meta[name="theme-color"][data-dynamic-theme]')
  if (meta) {
    meta.content = resolved === "dark" ? THEME_COLOR_DARK : THEME_COLOR_LIGHT
  }
}

export function applyLocaleToDom(locale: Locale): void {
  if (typeof document !== "undefined") {
    document.documentElement.lang = locale
  }
  if (i18next.language !== locale) {
    void i18next.changeLanguage(locale)
  }
}

export interface PreferencesState {
  theme: ThemePreference
  systemDark: boolean
  locale: Locale
  setTheme: (theme: ThemePreference) => void
  toggleTheme: () => void
  setSystemDark: (systemDark: boolean) => void
  setLocale: (locale: Locale) => void
  toggleLocale: () => void
}

const safeStorage = createJSONStorage<Pick<PreferencesState, "theme" | "locale">>(() => {
  if (typeof window === "undefined") {
    return {
      getItem: () => null,
      setItem: () => {},
      removeItem: () => {},
    }
  }
  return window.localStorage
})

export const usePreferencesStore = create<PreferencesState>()(
  persist(
    (set, get) => ({
      theme: "system",
      systemDark: true,
      locale: "en",
      setTheme: (rawTheme) => {
        const theme = parseThemePreference(rawTheme)
        set({ theme })
        applyThemeToDom(theme, get().systemDark)
      },
      toggleTheme: () => {
        const { theme, systemDark } = get()
        const next = nextQuickTheme(resolveTheme(theme, systemDark))
        set({ theme: next })
        applyThemeToDom(next, systemDark)
      },
      setSystemDark: (systemDark) => {
        set({ systemDark })
        applyThemeToDom(get().theme, systemDark)
      },
      setLocale: (rawLocale) => {
        const locale = parseLocale(rawLocale)
        set({ locale })
        applyLocaleToDom(locale)
      },
      toggleLocale: () => {
        const next = nextLocale(get().locale)
        set({ locale: next })
        applyLocaleToDom(next)
      },
    }),
    {
      name: PREFERENCES_STORAGE_KEY,
      storage: safeStorage,
      skipHydration: true,
      partialize: (state) => ({
        theme: state.theme,
        locale: state.locale,
      }),
      onRehydrateStorage: () => (state) => {
        if (!state) return
        const theme = parseThemePreference(state.theme)
        const locale = parseLocale(state.locale)
        const systemDark = readSystemPrefersDark()
        applyThemeToDom(theme, systemDark)
        applyLocaleToDom(locale)
      },
    },
  ),
)

export function selectResolvedTheme(state: PreferencesState): ResolvedTheme {
  return resolveTheme(state.theme, state.systemDark)
}

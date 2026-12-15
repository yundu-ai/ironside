import { beforeEach, describe, expect, it } from "vitest"

import { i18next } from "@/lib/i18n"

import {
  nextQuickTheme,
  parseThemePreference,
  resolveTheme,
  selectResolvedTheme,
  usePreferencesStore,
} from "./preferences"

describe("preferences zustand store", () => {
  beforeEach(() => {
    usePreferencesStore.setState({
      theme: "system",
      systemDark: true,
      locale: "en",
    })
    void i18next.changeLanguage("en")
  })

  it("parses valid preferences and falls back to system", () => {
    expect(parseThemePreference("light")).toBe("light")
    expect(parseThemePreference("dark")).toBe("dark")
    expect(parseThemePreference("system")).toBe("system")
    expect(parseThemePreference(null)).toBe("system")
    expect(parseThemePreference(undefined)).toBe("system")
    expect(parseThemePreference("sepia")).toBe("system")
  })

  it("resolves explicit theme preferences over system dark mode", () => {
    expect(resolveTheme("light", true)).toBe("light")
    expect(resolveTheme("dark", false)).toBe("dark")
    expect(resolveTheme("system", true)).toBe("dark")
    expect(resolveTheme("system", false)).toBe("light")
    expect(nextQuickTheme("dark")).toBe("light")
    expect(nextQuickTheme("light")).toBe("dark")
  })

  it("updates theme and resolved selector through store actions", () => {
    const store = usePreferencesStore.getState()
    expect(selectResolvedTheme(usePreferencesStore.getState())).toBe("dark")

    store.setTheme("light")
    expect(usePreferencesStore.getState().theme).toBe("light")
    expect(selectResolvedTheme(usePreferencesStore.getState())).toBe("light")

    store.toggleTheme()
    expect(usePreferencesStore.getState().theme).toBe("dark")
    expect(selectResolvedTheme(usePreferencesStore.getState())).toBe("dark")

    store.setTheme("system")
    store.setSystemDark(false)
    expect(selectResolvedTheme(usePreferencesStore.getState())).toBe("light")
  })

  it("switches locale and syncs i18next language", () => {
    const store = usePreferencesStore.getState()
    store.setLocale("zh-CN")
    expect(usePreferencesStore.getState().locale).toBe("zh-CN")
    expect(i18next.language).toBe("zh-CN")

    store.toggleLocale()
    expect(usePreferencesStore.getState().locale).toBe("en")
    expect(i18next.language).toBe("en")
  })

  it("preserves stored theme and locale when rehydrating before systemDark sync", async () => {
    const saved = JSON.stringify({ state: { theme: "light", locale: "zh-CN" }, version: 0 })
    const memory = new Map<string, string>([["ironside-preferences", saved]])
    usePreferencesStore.persist.setOptions({
      storage: {
        getItem: (name) => {
          const raw = memory.get(name)
          return raw ? JSON.parse(raw) : null
        },
        setItem: (name, value) => {
          memory.set(name, JSON.stringify(value))
        },
        removeItem: (name) => {
          memory.delete(name)
        },
      },
    })

    await usePreferencesStore.persist.rehydrate()
    usePreferencesStore.getState().setSystemDark(false)

    expect(usePreferencesStore.getState().theme).toBe("light")
    expect(usePreferencesStore.getState().locale).toBe("zh-CN")
    expect(i18next.language).toBe("zh-CN")
    expect(memory.get("ironside-preferences")).toContain('"theme":"light"')
    expect(memory.get("ironside-preferences")).toContain('"locale":"zh-CN"')
  })
})

import { MonitorIcon, MoonIcon, SunIcon } from "@phosphor-icons/react"
import { cn } from "cn"
import { useTranslation } from "react-i18next"

import type { Locale } from "@/lib/i18n"
import { selectResolvedTheme, type ThemePreference, usePreferencesStore } from "@/stores/preferences"

interface LocaleSwitchProps {
  showFullLabels?: boolean
  className?: string
}

const LOCALE_OPTIONS: ReadonlyArray<{ value: Locale; shortLabel: string; fullLabel: string }> = [
  { value: "en", shortLabel: "EN", fullLabel: "English" },
  { value: "zh-CN", shortLabel: "中文", fullLabel: "简体中文" },
]

export function LocaleSwitch({ showFullLabels = false, className }: LocaleSwitchProps) {
  const { t } = useTranslation()
  const locale = usePreferencesStore((state) => state.locale)
  const setLocale = usePreferencesStore((state) => state.setLocale)

  return (
    <div role="group" aria-label={t("controls.languageGroup")} className={cn("iron-seg", className)}>
      {LOCALE_OPTIONS.map((option) => {
        const active = locale === option.value
        return (
          <button
            key={option.value}
            type="button"
            className="iron-seg__btn"
            aria-pressed={active}
            aria-label={option.value === "zh-CN" ? t("controls.switchToZh") : t("controls.switchToEn")}
            onClick={() => setLocale(option.value)}
          >
            <span className="iron-seg__label">{showFullLabels ? option.fullLabel : option.shortLabel}</span>
          </button>
        )
      })}
    </div>
  )
}

export function CompactLocaleButton({ className }: { className?: string }) {
  const { t } = useTranslation()
  const locale = usePreferencesStore((state) => state.locale)
  const toggleLocale = usePreferencesStore((state) => state.toggleLocale)
  const isZh = locale === "zh-CN"

  return (
    <button
      type="button"
      className={cn("iron-hit", className)}
      onClick={toggleLocale}
      aria-label={isZh ? t("controls.switchToEn") : t("controls.switchToZh")}
    >
      <span className="iron-seg__label">{isZh ? "EN" : "中"}</span>
    </button>
  )
}

interface ThemeSwitchProps {
  showLabels?: boolean
  className?: string
}

const THEME_OPTIONS: ReadonlyArray<{
  value: ThemePreference
  labelKey: "controls.themeSystem" | "controls.themeLight" | "controls.themeDark"
  Icon: typeof MonitorIcon
}> = [
  { value: "system", labelKey: "controls.themeSystem", Icon: MonitorIcon },
  { value: "light", labelKey: "controls.themeLight", Icon: SunIcon },
  { value: "dark", labelKey: "controls.themeDark", Icon: MoonIcon },
]

export function ThemeSwitch({ showLabels = false, className }: ThemeSwitchProps) {
  const { t } = useTranslation()
  const theme = usePreferencesStore((state) => state.theme)
  const setTheme = usePreferencesStore((state) => state.setTheme)

  return (
    <div role="group" aria-label={t("controls.themeGroup")} className={cn("iron-seg", className)}>
      {THEME_OPTIONS.map(({ value, labelKey, Icon }) => {
        const active = theme === value
        const label = t(labelKey)
        return (
          <button
            key={value}
            type="button"
            className={cn("iron-seg__btn", !showLabels && "px-2")}
            aria-pressed={active}
            aria-label={label}
            title={label}
            onClick={() => setTheme(value)}
          >
            <Icon className="iron-seg__icon" weight={active ? "fill" : "regular"} aria-hidden="true" />
            {showLabels ? <span className="iron-seg__label">{label}</span> : null}
          </button>
        )
      })}
    </div>
  )
}

export function CompactThemeButton({ className }: { className?: string }) {
  const { t } = useTranslation()
  const resolved = usePreferencesStore(selectResolvedTheme)
  const toggleTheme = usePreferencesStore((state) => state.toggleTheme)
  const isDark = resolved === "dark"

  return (
    <button
      type="button"
      className={cn("iron-hit", className)}
      onClick={toggleTheme}
      aria-label={isDark ? t("controls.switchToLight") : t("controls.switchToDark")}
    >
      {isDark ? (
        <SunIcon className="iron-seg__icon" weight="regular" aria-hidden="true" />
      ) : (
        <MoonIcon className="iron-seg__icon" weight="regular" aria-hidden="true" />
      )}
    </button>
  )
}

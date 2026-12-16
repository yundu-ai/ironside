import { createInstance } from "i18next"
import { initReactI18next } from "react-i18next"

import { en } from "./en"
import type { TranslationSchema } from "./types"
import { zh } from "./zh"

export type Locale = "en" | "zh-CN"

const resources: Record<Locale, { translation: TranslationSchema }> = {
  en: { translation: en },
  "zh-CN": { translation: zh },
}

export function parseLocale(raw: string | null | undefined): Locale {
  if (!raw) return "en"
  const normalized = raw.trim().toLowerCase()
  if (normalized === "zh" || normalized === "zh-cn" || normalized.startsWith("zh-")) {
    return "zh-CN"
  }
  return "en"
}

export function nextLocale(current: Locale): Locale {
  return current === "en" ? "zh-CN" : "en"
}

const i18next = createInstance()

void i18next.use(initReactI18next).init({
    resources,
    lng: "en",
    fallbackLng: "en",
    defaultNS: "translation",
    initAsync: false,
    returnNull: false,
    interpolation: {
      escapeValue: false,
    },
    react: {
      useSuspense: false,
    },
  })

declare module "i18next" {
  interface CustomTypeOptions {
    defaultNS: "translation"
    resources: {
      translation: TranslationSchema
    }
  }
}

export { i18next }
export type { TranslationSchema }

import { createInstance } from "i18next"
import { initReactI18next } from "react-i18next"

import enCommon from "@/locales/en/common.json"
import enDocs from "@/locales/en/docs.json"
import enHome from "@/locales/en/home.json"
import zhCommon from "@/locales/zh-CN/common.json"
import zhDocs from "@/locales/zh-CN/docs.json"
import zhHome from "@/locales/zh-CN/home.json"

export type Locale = "en" | "zh-CN"

export const resources = {
  en: {
    common: enCommon,
    home: enHome,
    docs: enDocs,
  },
  "zh-CN": {
    common: zhCommon,
    home: zhHome,
    docs: zhDocs,
  },
} as const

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
  ns: ["common", "home", "docs"],
  defaultNS: "common",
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
    defaultNS: "common"
    resources: (typeof resources)["en"]
  }
}

export { i18next }

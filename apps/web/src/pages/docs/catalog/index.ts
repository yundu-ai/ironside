import type { Locale } from "@/lib/i18n"

import { DOC_PAGES_EN } from "./en"
import type { DocPage } from "./types"
import { DOC_PAGES_ZH } from "./zh"

export { DOC_GROUPS, type DocCodeBlock, type DocGroupId, type DocPage, type DocSection, type DocTable } from "./types"

export function getDocPages(locale: Locale = "en"): DocPage[] {
  return locale === "zh-CN" ? DOC_PAGES_ZH : DOC_PAGES_EN
}

export function getDocBySlug(slug: string, locale: Locale = "en"): DocPage | undefined {
  return getDocPages(locale).find((page) => page.slug === slug)
}

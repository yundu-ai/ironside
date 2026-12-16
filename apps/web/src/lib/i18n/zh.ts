import type { TranslationSchema } from "./types"
import { zhSections } from "./zh-sections"
import { zhSite } from "./zh-site"

export const zh: TranslationSchema = {
  ...zhSite,
  ...zhSections,
}

import { enSections } from "./en-sections"
import { enSite } from "./en-site"

export const en = {
  ...enSite,
  ...enSections,
} as const

import { describe, expect, it } from "vitest"

import { getDocBySlug, getDocPages } from "./index"

describe("bilingual docs catalog", () => {
  it("keeps identical slugs, groups and section ids across en and zh-CN", () => {
    const enPages = getDocPages("en")
    const zhPages = getDocPages("zh-CN")

    expect(zhPages).toHaveLength(enPages.length)
    for (let i = 0; i < enPages.length; i++) {
      const enPage = enPages[i]
      const zhPage = zhPages[i]
      expect(zhPage?.slug).toBe(enPage?.slug)
      expect(zhPage?.group).toBe(enPage?.group)
      expect(zhPage?.sections.map((s) => s.id)).toEqual(enPage?.sections.map((s) => s.id))
    }
  })

  it("looks up docs by slug in both languages", () => {
    expect(getDocBySlug("backends", "en")?.title).toContain("GPU")
    expect(getDocBySlug("backends", "zh-CN")?.title).toContain("后端")
    expect(getDocBySlug("agent-kernel", "en")?.title).toContain("Agent Kernel")
    expect(getDocBySlug("agent-kernel", "zh-CN")?.title).toContain("Agent Kernel")
    expect(getDocBySlug("missing", "zh-CN")).toBeUndefined()
  })

  it("includes ADR-013 and ADR-014 in both languages", () => {
    const enAdrRows = getDocBySlug("adrs", "en")?.sections[0]?.table?.rows ?? []
    const zhAdrRows = getDocBySlug("adrs", "zh-CN")?.sections[0]?.table?.rows ?? []
    expect(enAdrRows.some((row) => row[0] === "ADR-013")).toBe(true)
    expect(enAdrRows.some((row) => row[0] === "ADR-014")).toBe(true)
    expect(zhAdrRows.some((row) => row[0] === "ADR-013")).toBe(true)
    expect(zhAdrRows.some((row) => row[0] === "ADR-014")).toBe(true)
  })

  it("omits internal ironside-xtask tooling from public docs", () => {
    for (const locale of ["en", "zh-CN"] as const) {
      const serialized = JSON.stringify(getDocPages(locale))
      expect(serialized).not.toContain("ironside-xtask")
      expect(serialized).not.toContain("crates/xtask")
    }
  })
})

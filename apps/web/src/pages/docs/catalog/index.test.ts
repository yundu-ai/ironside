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

  it("includes ADR-013 through ADR-027 and Native Atom glossary term in both languages", () => {
    const enAdrRows = getDocBySlug("adrs", "en")?.sections[0]?.table?.rows ?? []
    const zhAdrRows = getDocBySlug("adrs", "zh-CN")?.sections[0]?.table?.rows ?? []
    for (const id of [
      "ADR-013",
      "ADR-014",
      "ADR-015",
      "ADR-016",
      "ADR-017",
      "ADR-018",
      "ADR-019",
      "ADR-020",
      "ADR-021",
      "ADR-022",
      "ADR-023",
      "ADR-024",
      "ADR-025",
      "ADR-026",
      "ADR-027",
    ]) {
      expect(enAdrRows.some((row) => row[0] === id)).toBe(true)
      expect(zhAdrRows.some((row) => row[0] === id)).toBe(true)
    }

    const enAdr18 = enAdrRows.find((row) => row[0] === "ADR-018")?.[1] ?? ""
    const zhAdr18 = zhAdrRows.find((row) => row[0] === "ADR-018")?.[1] ?? ""
    expect(enAdr18).toContain("headless WASI")
    expect(zhAdr18).toContain("仅无头 WASI 与开发调试")

    for (const locale of ["en", "zh-CN"] as const) {
      const glossaryCoreRows = getDocBySlug("glossary", locale)?.sections[1]?.table?.rows ?? []
      expect(glossaryCoreRows.some((row) => row[0] === "Native Atom")).toBe(true)
    }
  })

  it("stays synchronized with the 22-crate five-layer workspace topology", () => {
    for (const locale of ["en", "zh-CN"] as const) {
      const arch = JSON.stringify(getDocBySlug("architecture", locale))
      const release = JSON.stringify(getDocBySlug("release", locale))
      expect(arch).toContain("ironside-debug")
      expect(arch).toContain("ironside-devtools")
      expect(arch).toContain("ironside-cli")
      expect(arch).toContain("ironside-xtask")
      expect(release).toContain("ironside-updater")
      expect(release).toContain("ironside-plugins")
      expect(release).toContain("19")
    }
  })
})

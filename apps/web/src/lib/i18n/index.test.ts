import { describe, expect, it } from "vitest"

import { en } from "./en"
import { i18next, nextLocale, parseLocale } from "./index"
import { zh } from "./zh"

describe("i18next configuration", () => {
  it("normalizes locale values safely", () => {
    expect(parseLocale("en")).toBe("en")
    expect(parseLocale("en-US")).toBe("en")
    expect(parseLocale("zh")).toBe("zh-CN")
    expect(parseLocale("zh-CN")).toBe("zh-CN")
    expect(parseLocale("zh-Hans")).toBe("zh-CN")
    expect(parseLocale(null)).toBe("en")
    expect(parseLocale(undefined)).toBe("en")
  })

  it("toggles cleanly between en and zh-CN", () => {
    expect(nextLocale("en")).toBe("zh-CN")
    expect(nextLocale("zh-CN")).toBe("en")
  })

  it("keeps equal structured list lengths across en and zh-CN", () => {
    expect(zh.showcase.items).toHaveLength(en.showcase.items.length)
    expect(zh.showcase.items.map((item) => item.id)).toEqual(en.showcase.items.map((item) => item.id))
    expect(zh.architecture.layers).toHaveLength(en.architecture.layers.length)
    expect(zh.runtime.initialTodos).toHaveLength(en.runtime.initialTodos.length)
    expect(zh.backends.shaderPipeline).toHaveLength(en.backends.shaderPipeline.length)
    expect(zh.backends.capabilityToggles).toHaveLength(en.backends.capabilityToggles.length)
    expect(zh.backends.releaseGates).toHaveLength(en.backends.releaseGates.length)
    expect(zh.crates.layerFilters).toHaveLength(en.crates.layerFilters.length)
    expect(zh.crates.items).toHaveLength(en.crates.items.length)
    expect(en.crates.items).toHaveLength(10)
    expect(en.crates.items.map((item) => item.name)).not.toContain("ironside-xtask")
    expect(zh.crates.items.map((item) => item.name)).not.toContain("ironside-xtask")
    expect(en.crates.items.filter((item) => item.published)).toHaveLength(8)
    expect(zh.crates.items.filter((item) => item.published)).toHaveLength(8)
    expect(zh.crates.proofCounts).toHaveLength(en.crates.proofCounts.length)
    expect(zh.platforms.examples).toHaveLength(en.platforms.examples.length)
    expect(zh.platforms.list).toHaveLength(en.platforms.list.length)
    expect(zh.faq.items).toHaveLength(en.faq.items.length)
  })

  it("stays aligned on v0.4.0 across English and Simplified Chinese bundles", () => {
    for (const bundle of [en, zh]) {
      const serialized = JSON.stringify(bundle)
      expect(serialized).toContain("v0.4.0")
      expect(serialized).not.toContain("v0.3.")
      expect(serialized).not.toContain("9 crates")
      expect(serialized).not.toContain("ADR-012")
    }
  })

  it("interpolates placeholders in both English and Simplified Chinese via i18next", () => {
    const tEn = i18next.getFixedT("en")
    const tZh = i18next.getFixedT("zh-CN")

    expect(tEn("backends.capabilitiesEnabled", { active: 3, total: 4 })).toBe("3 of 4 enabled")
    expect(tZh("backends.capabilitiesEnabled", { active: 3, total: 4 })).toBe("已启用 3 / 4 项")
    expect(tEn("runtime.activeBadge", { count: 3 })).toBe("3 active")
    expect(tZh("runtime.activeBadge", { count: 3 })).toBe("3 项待办")
    expect(tEn("docs.sectionsCount", { count: 3 })).toBe("3 sections")
    expect(tZh("docs.sectionsCount", { count: 3 })).toBe("共 3 节")
  })
})

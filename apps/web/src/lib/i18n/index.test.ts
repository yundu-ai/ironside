import { describe, expect, it } from "vitest"

import { i18next, nextLocale, parseLocale, resources } from "./index"

function collectShape(value: unknown, prefix = ""): string[] {
  if (Array.isArray(value)) {
    const entries = [`${prefix}#len=${value.length}`]
    value.forEach((item, idx) => {
      entries.push(...collectShape(item, `${prefix}[${idx}]`))
    })
    return entries
  }
  if (value && typeof value === "object") {
    return Object.keys(value)
      .toSorted()
      .flatMap((key) => {
        const nextPrefix = prefix ? `${prefix}.${key}` : key
        return collectShape((value as Record<string, unknown>)[key], nextPrefix)
      })
  }
  return [`${prefix}:${typeof value}`]
}

describe("i18next JSON namespaces", () => {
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

  it("keeps identical nested key shapes across en and zh-CN JSON namespaces", () => {
    expect(collectShape(resources["zh-CN"].common)).toEqual(collectShape(resources.en.common))
    expect(collectShape(resources["zh-CN"].home)).toEqual(collectShape(resources.en.home))
    expect(collectShape(resources["zh-CN"].docs)).toEqual(collectShape(resources.en.docs))

    expect(resources.en.home.crates.items).toHaveLength(12)
    expect(resources.en.home.crates.items.map((item) => item.name)).not.toContain("ironside-xtask")
    expect(resources["zh-CN"].home.crates.items.map((item) => item.name)).not.toContain("ironside-xtask")
    expect(resources.en.home.crates.items.filter((item) => item.published)).toHaveLength(10)
    expect(resources["zh-CN"].home.crates.items.filter((item) => item.published)).toHaveLength(10)
  })

  it("stays aligned on v0.4.0 across English and Simplified Chinese bundles", () => {
    for (const bundle of [resources.en, resources["zh-CN"]]) {
      const serialized = JSON.stringify(bundle)
      expect(serialized).toContain("v0.4.0")
      expect(serialized).not.toContain("v0.3.")
      expect(serialized).not.toContain("9 crates")
      expect(serialized).not.toContain("ADR-012")
    }
  })

  it("interpolates placeholders across namespaces in both languages", () => {
    const tHomeEn = i18next.getFixedT("en", "home")
    const tHomeZh = i18next.getFixedT("zh-CN", "home")
    const tDocsEn = i18next.getFixedT("en", "docs")
    const tDocsZh = i18next.getFixedT("zh-CN", "docs")

    expect(tHomeEn("runtime.activeBadge", { count: 3 })).toBe("3 active")
    expect(tHomeZh("runtime.activeBadge", { count: 3 })).toBe("3 项待办")
    expect(tHomeEn("runtime.actionToggleTodo", { id: 2, state: "done" })).toBe("ToggleTodo(id=2) -> done")
    expect(tHomeZh("runtime.actionToggleTodo", { id: 2, state: "已完成" })).toBe("ToggleTodo(id=2) -> 已完成")
    expect(tDocsEn("sectionsCount", { count: 3 })).toBe("3 sections")
    expect(tDocsZh("sectionsCount", { count: 3 })).toBe("共 3 节")
  })
})

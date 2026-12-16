import { describe, expect, it } from "vitest"

import { highlightCode } from "./highlight"

describe("highlightCode", () => {
  it("tokenizes Rust syntax with distinct theme colors", () => {
    const snippet = `use ironside_ui::*;\n\nfn main() {\n    let count = 42;\n}\n`
    const lines = highlightCode(snippet, "rust")

    // Trailing EOF newline is stripped while internal empty line is preserved
    expect(lines).toHaveLength(5)
    expect(lines[1]?.tokens).toHaveLength(0)

    const reconstructed = lines.map((line) => line.tokens.map((t) => t.content).join("")).join("\n")
    expect(reconstructed).toBe("use ironside_ui::*;\n\nfn main() {\n    let count = 42;\n}")

    const uniqueColors = new Set(
      lines.flatMap((line) => line.tokens.map((t) => t.color).filter((c): c is string => Boolean(c))),
    )
    expect(uniqueColors.size).toBeGreaterThanOrEqual(3)

    const lineOffsets = lines.map((line) => line.offset)
    expect(new Set(lineOffsets).size).toBe(lines.length)
  })

  it("tokenizes Bash commands and comments", () => {
    const snippet = "# Run example\ncargo run -p ironside-ui --example hello-world"
    const lines = highlightCode(snippet, "bash")

    expect(lines).toHaveLength(2)
    const commentColor = lines[0]?.tokens[0]?.color
    const commandColors = new Set(lines[1]?.tokens.map((t) => t.color))

    expect(commentColor).toBeDefined()
    expect(commandColors.size).toBeGreaterThanOrEqual(3)
  })

  it("falls back cleanly to plain text for unknown languages", () => {
    const snippet = "plain line 1\n\nplain line 3"
    const lines = highlightCode(snippet, "unknown-dsl")

    expect(lines).toHaveLength(3)
    expect(lines[0]?.tokens[0]?.content).toBe("plain line 1")
    expect(lines[0]?.tokens[0]?.color).toBeUndefined()
    expect(lines[1]?.tokens).toHaveLength(0)
    expect(lines[2]?.tokens[0]?.content).toBe("plain line 3")
  })
})

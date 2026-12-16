import { createHighlighterCoreSync, type HighlighterCore } from "shiki/core"
import { createJavaScriptRegexEngine } from "shiki/engine/javascript"
import bash from "shiki/langs/bash.mjs"
import json from "shiki/langs/json.mjs"
import rust from "shiki/langs/rust.mjs"
import toml from "shiki/langs/toml.mjs"
import githubDarkDefault from "shiki/themes/github-dark-default.mjs"

const CODE_THEME = "github-dark-default"
const MAX_CACHE_ENTRIES = 128

const FONT_STYLE_ITALIC = 1
const FONT_STYLE_BOLD = 2
const FONT_STYLE_UNDERLINE = 4

export interface HighlightedSpan {
  offset: number
  content: string
  color?: string
  italic?: boolean
  bold?: boolean
  underline?: boolean
}

export interface HighlightedLine {
  offset: number
  tokens: HighlightedSpan[]
}

let highlighterInstance: HighlighterCore | null = null
let loadedLangSet: Set<string> | null = null
const tokenCache = new Map<string, HighlightedLine[]>()

function getHighlighter(): { highlighter: HighlighterCore; supportedLangs: Set<string> } {
  if (!highlighterInstance || !loadedLangSet) {
    highlighterInstance = createHighlighterCoreSync({
      themes: [githubDarkDefault],
      langs: [rust, bash, toml, json],
      engine: createJavaScriptRegexEngine(),
    })
    loadedLangSet = new Set(highlighterInstance.getLoadedLanguages())
  }
  return { highlighter: highlighterInstance, supportedLangs: loadedLangSet }
}

function tokenizePlainText(normalized: string): HighlightedLine[] {
  const rawLines = normalized.split("\n")
  let cursor = 0
  return rawLines.map((lineText) => {
    const lineOffset = cursor
    cursor += lineText.length + 1
    return {
      offset: lineOffset,
      tokens: lineText.length > 0 ? [{ offset: lineOffset, content: lineText }] : [],
    }
  })
}

export function highlightCode(code: string, lang: string): HighlightedLine[] {
  const normalized = code.replace(/\r\n/g, "\n").replace(/\n$/, "")
  const requestedLang = lang.trim().toLowerCase()
  const cacheKey = `${requestedLang}\0${normalized}`

  const cached = tokenCache.get(cacheKey)
  if (cached) {
    return cached
  }

  const { highlighter, supportedLangs } = getHighlighter()
  let lines: HighlightedLine[]

  if (!requestedLang || !supportedLangs.has(requestedLang)) {
    lines = tokenizePlainText(normalized)
  } else {
    const result = highlighter.codeToTokens(normalized, {
      lang: requestedLang,
      theme: CODE_THEME,
    })

    let cursor = 0
    lines = result.tokens.map((rawLine) => {
      const lineOffset = cursor
      let lineLength = 0
      const tokens: HighlightedSpan[] = rawLine.map((token) => {
        lineLength += token.content.length
        const fontStyle = token.fontStyle ?? 0
        return {
          offset: token.offset,
          content: token.content,
          color: token.color,
          italic: (fontStyle & FONT_STYLE_ITALIC) !== 0 || undefined,
          bold: (fontStyle & FONT_STYLE_BOLD) !== 0 || undefined,
          underline: (fontStyle & FONT_STYLE_UNDERLINE) !== 0 || undefined,
        }
      })
      cursor += lineLength + 1
      return { offset: lineOffset, tokens }
    })
  }

  if (tokenCache.size >= MAX_CACHE_ENTRIES) {
    const oldestKey = tokenCache.keys().next().value
    if (oldestKey !== undefined) {
      tokenCache.delete(oldestKey)
    }
  }
  tokenCache.set(cacheKey, lines)

  return lines
}

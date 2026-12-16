import { Fragment, useMemo } from "react"

import { highlightCode } from "@/lib/highlight"

export interface HighlightedCodeProps {
  code: string
  lang: string
  className?: string
}

export function HighlightedCode({ code, lang, className }: HighlightedCodeProps) {
  const lines = useMemo(() => highlightCode(code, lang), [code, lang])

  return (
    <code className={className} data-lang={lang}>
      {lines.map((line, index) => (
        <Fragment key={line.offset}>
          {index > 0 ? "\n" : null}
          {line.tokens.map((token) => (
            <span
              key={token.offset}
              style={
                token.color || token.italic || token.bold || token.underline
                  ? {
                      color: token.color,
                      fontStyle: token.italic ? "italic" : undefined,
                      fontWeight: token.bold ? 600 : undefined,
                      textDecoration: token.underline ? "underline" : undefined,
                    }
                  : undefined
              }
            >
              {token.content}
            </span>
          ))}
        </Fragment>
      ))}
    </code>
  )
}

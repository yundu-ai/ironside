export type DocGroupId = "getting-started" | "core-architecture" | "rendering-host" | "reference"

export const DOC_GROUPS: ReadonlyArray<DocGroupId> = [
  "getting-started",
  "core-architecture",
  "rendering-host",
  "reference",
]

export interface DocCodeBlock {
  filename: string
  lang: string
  code: string
}

export interface DocTable {
  headers: string[]
  rows: string[][]
}

export interface DocSection {
  id: string
  heading: string
  paragraphs?: string[]
  bullets?: string[]
  code?: DocCodeBlock
  table?: DocTable
}

export interface DocPage {
  slug: string
  group: DocGroupId
  order: number
  tag: string
  title: string
  summary: string
  sections: DocSection[]
}

import { ArrowRightIcon, BookOpenTextIcon, CheckIcon, CopyIcon, MagnifyingGlassIcon } from "@phosphor-icons/react"
import { Link } from "@tanstack/react-router"
import { useDeferredValue, useEffect, useState } from "react"
import { useTranslation } from "react-i18next"

import { Footer } from "@/components/site/footer"
import { HighlightedCode } from "@/components/site/highlighted-code"
import { Nav } from "@/components/site/nav"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card"
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from "@/components/ui/empty"
import { InputGroup, InputGroupAddon, InputGroupInput } from "@/components/ui/input-group"
import { MagicCard } from "@/components/ui/magic-card"
import { Separator } from "@/components/ui/separator"
import { ShineBorder } from "@/components/ui/shine-border"
import { copyTextToClipboard } from "@/lib/clipboard"
import { usePreferencesStore } from "@/stores/preferences"

import { DOC_GROUPS, type DocGroupId, getDocPages } from "./catalog"

const QUICK_CMDS = [
  "cargo run -p ironside-ui --example todo-agent -- --json observe",
  "cargo run -p ironside-ui --example todo-list-gpu",
  "cargo run -p ironside-ui --example todo-list",
]

export function DocsHubPage() {
  const { t } = useTranslation("docs")
  const locale = usePreferencesStore((state) => state.locale)
  const [query, setQuery] = useState("")
  const deferredQuery = useDeferredValue(query)
  const [activeGroup, setActiveGroup] = useState<"all" | DocGroupId>("all")
  const [copiedCmd, setCopiedCmd] = useState<string | null>(null)

  const pageTitle = t("meta.docsTitle")
  useEffect(() => {
    document.title = pageTitle
  }, [pageTitle])

  const docPages = getDocPages(locale)
  const groupLabels = t("groups", { returnObjects: true })

  const q = deferredQuery.trim().toLowerCase()
  const filteredPages = docPages.filter((page) => {
    if (activeGroup !== "all" && page.group !== activeGroup) return false
    if (!q) return true
    const hay = [
      page.title,
      page.summary,
      groupLabels[page.group],
      ...page.sections.map((s) => `${s.heading} ${(s.paragraphs ?? []).join(" ")}`),
    ]
      .join(" ")
      .toLowerCase()
    return hay.includes(q)
  })

  async function onCopy(cmd: string) {
    const ok = await copyTextToClipboard(cmd)
    if (!ok) {
      setCopiedCmd(null)
      return
    }
    setCopiedCmd(cmd)
    window.setTimeout(() => setCopiedCmd((c) => (c === cmd ? null : c)), 1600)
  }

  return (
    <>
      <Nav currentPage="docs" />
      <main id="top" className="min-h-svh bg-background pbs-(--nav-h)">
        <div className="wrap flex flex-col gap-10 py-14 sm:py-20">
          <div className="grid grid-cols-12 items-end gap-6">
            <div className="col-span-12 flex flex-col gap-4 lg:col-span-7">
              <div className="flex items-center gap-2">
                <Badge variant="accent">{t("badgeVersion")}</Badge>
                <Badge variant="secondary">{t("badgeToolchain")}</Badge>
              </div>
              <h1 className="text-[clamp(34px,2.5vw+24px,56px)] leading-[1.08] font-medium tracking-[-0.03em]">
                {t("title")}
              </h1>
              <p className="max-w-[52ch] text-lg leading-relaxed text-muted-foreground">{t("summary")}</p>

              <div className="max-w-lg pbs-1">
                <label htmlFor="docs-search-input" className="sr-only">
                  {t("searchLabel")}
                </label>
                <InputGroup className="h-12 bg-surface">
                  <InputGroupAddon align="inline-start">
                    <MagnifyingGlassIcon aria-hidden="true" />
                  </InputGroupAddon>
                  <InputGroupInput
                    id="docs-search-input"
                    type="search"
                    value={query}
                    onChange={(e) => setQuery(e.target.value)}
                    placeholder={t("searchPlaceholder")}
                    className="h-12 text-base"
                  />
                </InputGroup>
              </div>
            </div>

            <div className="relative col-span-12 flex flex-col gap-2.5 overflow-hidden rounded-lg border border-border bg-surface p-5 lg:col-span-5">
              <ShineBorder duration={14} />
              <span className="font-mono text-[13px] text-muted-foreground">{t("fastestStart")}</span>
              {QUICK_CMDS.map((cmd) => {
                const done = copiedCmd === cmd
                return (
                  <div
                    key={cmd}
                    className="flex items-center justify-between gap-2 rounded-sm border border-border bg-code-bg px-3 py-2"
                  >
                    <HighlightedCode code={cmd} lang="bash" className="truncate font-mono text-xs text-foreground" />
                    <Button
                      type="button"
                      variant="ghost"
                      size="xs"
                      onClick={() => onCopy(cmd)}
                      aria-label={t("copyAria", { target: cmd })}
                    >
                      {done ? (
                        <CheckIcon data-icon="inline-start" aria-hidden="true" />
                      ) : (
                        <CopyIcon data-icon="inline-start" aria-hidden="true" />
                      )}
                      <span>{done ? t("copied") : t("copy")}</span>
                    </Button>
                  </div>
                )
              })}
            </div>
          </div>

          <div className="flex flex-wrap items-center gap-2">
            {(["all", ...DOC_GROUPS] as const).map((group) => (
              <Button
                key={group}
                type="button"
                variant={activeGroup === group ? "default" : "outline"}
                size="sm"
                onClick={() => setActiveGroup(group)}
              >
                {group === "all" ? t("allGroups") : groupLabels[group]}
              </Button>
            ))}
          </div>

          <Separator />

          {filteredPages.length === 0 ? (
            <Empty className="border border-border bg-surface/50 py-14">
              <EmptyHeader>
                <EmptyMedia variant="icon">
                  <BookOpenTextIcon aria-hidden="true" />
                </EmptyMedia>
                <EmptyTitle>{t("emptyTitle")}</EmptyTitle>
                <EmptyDescription>{t("emptyDescription", { query })}</EmptyDescription>
              </EmptyHeader>
              <Button
                type="button"
                variant="outline"
                onClick={() => {
                  setQuery("")
                  setActiveGroup("all")
                }}
              >
                {t("resetFilter")}
              </Button>
            </Empty>
          ) : (
            <div className="grid grid-cols-1 gap-6 md:grid-cols-2 lg:grid-cols-3">
              {filteredPages.map((doc) => (
                <Link key={doc.slug} to="/docs/$slug" params={{ slug: doc.slug }} className="group no-underline">
                  <MagicCard className="h-full rounded-lg transition-transform duration-150 group-hover:-translate-y-0.5">
                    <Card className="h-full rounded-lg border-0 bg-transparent py-6 ring-0">
                      <CardHeader className="gap-2 px-6">
                        <div className="flex items-center justify-between gap-2">
                          <span className="font-mono text-xs text-primary">{doc.tag}</span>
                          <Badge variant="secondary">{groupLabels[doc.group]}</Badge>
                        </div>
                        <CardTitle className="text-xl font-medium text-foreground">{doc.title}</CardTitle>
                        <CardDescription className="text-base leading-relaxed text-muted-foreground">
                          {doc.summary}
                        </CardDescription>
                      </CardHeader>
                      <CardContent className="mbs-auto flex items-center justify-between px-6 pbs-2 font-mono text-[13px] text-foreground">
                        <span>{t("sectionsCount", { count: doc.sections.length })}</span>
                        <ArrowRightIcon
                          size={16}
                          className="transition-transform duration-150 group-hover:translate-x-1"
                          aria-hidden="true"
                        />
                      </CardContent>
                    </Card>
                  </MagicCard>
                </Link>
              ))}
            </div>
          )}
        </div>
      </main>
      <Footer />
    </>
  )
}

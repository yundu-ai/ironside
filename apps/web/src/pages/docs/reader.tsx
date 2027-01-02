import { ArrowLeftIcon, ArrowRightIcon, CheckIcon, CopyIcon } from "@phosphor-icons/react"
import { Link } from "@tanstack/react-router"
import { cn } from "cn"
import { useEffect, useState } from "react"
import { useTranslation } from "react-i18next"

import { Footer } from "@/components/site/footer"
import { HighlightedCode } from "@/components/site/highlighted-code"
import { Nav } from "@/components/site/nav"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { Separator } from "@/components/ui/separator"
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table"
import { copyTextToClipboard } from "@/lib/clipboard"
import { usePreferencesStore } from "@/stores/preferences"

import { DOC_GROUPS, getDocBySlug, getDocPages } from "./catalog"

function CopyableCodeBlock({ filename, lang, code }: { filename: string; lang: string; code: string }) {
  const { t } = useTranslation("docs")
  const [copied, setCopied] = useState(false)

  async function onCopy() {
    const ok = await copyTextToClipboard(code)
    if (!ok) {
      setCopied(false)
      return
    }
    setCopied(true)
    window.setTimeout(() => setCopied(false), 1600)
  }

  return (
    <div className="overflow-clip rounded-md border border-input bg-code-bg">
      <div className="flex items-center justify-between gap-3 border-be border-border bg-surface/70 px-4 py-2 font-mono text-[13px] text-muted-foreground">
        <span>{filename}</span>
        <Button
          type="button"
          variant="ghost"
          size="xs"
          onClick={onCopy}
          aria-label={t("copyAria", { target: filename })}
        >
          {copied ? (
            <>
              <CheckIcon data-icon="inline-start" aria-hidden="true" />
              <span>{t("copied")}</span>
            </>
          ) : (
            <>
              <CopyIcon data-icon="inline-start" aria-hidden="true" />
              <span>{t("copy")}</span>
            </>
          )}
        </Button>
      </div>
      <pre className="m-0 overflow-x-auto p-4 font-mono text-sm leading-relaxed text-foreground">
        <HighlightedCode code={code} lang={lang} />
      </pre>
    </div>
  )
}

export function Reader({ slug }: { slug: string }) {
  const { t } = useTranslation("docs")
  const locale = usePreferencesStore((state) => state.locale)
  const docPages = getDocPages(locale)
  const page = getDocBySlug(slug, locale)
  const groupLabels = t("groups", { returnObjects: true })

  const computedTitle = page ? `${page.title} — ${t("meta.docSuffix")}` : t("meta.notFoundTitle")
  useEffect(() => {
    document.title = computedTitle
  }, [computedTitle])

  const sectionIds = page?.sections.map((s) => s.id) ?? []
  const sectionKey = sectionIds.join("\u001f")
  const [activeSectionId, setActiveSectionId] = useState<string>("")
  const currentSectionId = sectionIds.includes(activeSectionId) ? activeSectionId : (sectionIds[0] ?? "")

  useEffect(() => {
    const ids = sectionKey ? sectionKey.split("\u001f") : []
    if (ids.length === 0) return

    let rafId = 0
    const updateActive = () => {
      rafId = 0
      const nearBottom = window.innerHeight + window.scrollY >= document.documentElement.scrollHeight - 24
      if (nearBottom) {
        setActiveSectionId(ids[ids.length - 1] ?? "")
        return
      }
      let current = ids[0] ?? ""
      for (const id of ids) {
        const el = document.getElementById(id)
        if (!el) continue
        if (el.getBoundingClientRect().top <= 136) {
          current = id
        } else {
          break
        }
      }
      setActiveSectionId(current)
    }

    const onScroll = () => {
      if (rafId !== 0) return
      rafId = window.requestAnimationFrame(updateActive)
    }

    onScroll()
    window.addEventListener("scroll", onScroll, { passive: true })
    window.addEventListener("resize", onScroll, { passive: true })
    return () => {
      if (rafId !== 0) window.cancelAnimationFrame(rafId)
      window.removeEventListener("scroll", onScroll)
      window.removeEventListener("resize", onScroll)
    }
  }, [sectionKey])

  if (!page) {
    return (
      <>
        <Nav currentPage="docs" />
        <main id="top" className="min-h-svh bg-background pbs-(--nav-h)">
          <div className="wrap flex flex-col items-start gap-5 py-24">
            <h1 className="text-4xl font-medium">{t("notFoundHeading")}</h1>
            <p className="text-base text-muted-foreground">
              {t("notFoundPrefix")} <code className="font-mono">{slug}</code> {t("notFoundSuffix")}
            </p>
            <Button render={<Link to="/docs" />} nativeButton={false}>
              {t("returnToHub")}
            </Button>
          </div>
        </main>
        <Footer />
      </>
    )
  }

  const currentIdx = docPages.findIndex((p) => p.slug === page.slug)
  const prevPage = currentIdx > 0 ? docPages[currentIdx - 1] : null
  const nextPage = currentIdx >= 0 && currentIdx < docPages.length - 1 ? docPages[currentIdx + 1] : null

  return (
    <>
      <Nav currentPage="docs" />
      <main id="top" className="min-h-svh bg-background pbs-(--nav-h)">
        <div className="wrap grid grid-cols-1 items-start gap-8 py-12 lg:grid-cols-[260px_minmax(0,1fr)] xl:grid-cols-[260px_minmax(0,1fr)_216px]">
          <aside
            className="flex flex-col gap-6 border-be border-border pbe-6 lg:sticky lg:inset-bs-[calc(var(--nav-h)+28px)] lg:border-e lg:border-be-0 lg:pe-5 lg:pbe-0"
            aria-label={t("sidebarAria")}
          >
            <Link
              to="/docs"
              className="inline-flex min-h-10 items-center gap-2 font-mono text-[13px] text-muted-foreground no-underline hover:text-foreground"
            >
              <ArrowLeftIcon size={14} aria-hidden="true" />
              <span>{t("allDocumentation")}</span>
            </Link>

            {DOC_GROUPS.map((group) => {
              const items = docPages.filter((p) => p.group === group)
              return (
                <div key={group} className="flex flex-col gap-1">
                  <p className="mbe-1 font-mono text-[13px] font-medium text-muted-foreground">{groupLabels[group]}</p>
                  {items.map((item) => {
                    const isCurrent = item.slug === page.slug
                    return (
                      <Link
                        key={item.slug}
                        to="/docs/$slug"
                        params={{ slug: item.slug }}
                        aria-current={isCurrent ? "page" : undefined}
                        className={cn(
                          "flex min-h-9 items-center rounded-lg px-3 py-1.5 text-[14px] leading-snug no-underline transition-colors",
                          isCurrent
                            ? "bg-primary/12 font-medium text-primary ring-1 ring-inset ring-primary/25"
                            : "text-muted-foreground hover:bg-surface/70 hover:text-foreground",
                        )}
                      >
                        {item.title}
                      </Link>
                    )
                  })}
                </div>
              )
            })}
          </aside>

          <article className="flex max-w-[72ch] min-w-0 flex-col gap-7">
            <div className="flex flex-col gap-3">
              <div className="flex items-center gap-2">
                <Badge variant="accent">{page.tag}</Badge>
                <Badge variant="secondary">v0.6.0</Badge>
              </div>
              <h1 className="text-[clamp(30px,2.2vw+22px,44px)] leading-[1.1] font-medium tracking-tight">
                {page.title}
              </h1>
              <p className="text-lg leading-relaxed text-muted-foreground">{page.summary}</p>
            </div>

            {page.sections.map((sec) => (
              <section key={sec.id} id={sec.id} className="flex scroll-mt-24 flex-col gap-4 pbs-2">
                <Separator />
                <h2 className="pbs-2 text-[26px] leading-snug font-medium text-foreground">{sec.heading}</h2>

                {sec.paragraphs?.map((para) => (
                  <p key={para} className="text-base leading-relaxed text-foreground/90">
                    {para}
                  </p>
                ))}

                {sec.bullets ? (
                  <ul className="m-0 flex flex-col gap-2 ps-5 text-base leading-relaxed text-foreground/90">
                    {sec.bullets.map((bullet) => (
                      <li key={bullet}>{bullet}</li>
                    ))}
                  </ul>
                ) : null}

                {sec.code ? (
                  <CopyableCodeBlock filename={sec.code.filename} lang={sec.code.lang} code={sec.code.code} />
                ) : null}

                {sec.table ? (
                  <div className="overflow-x-auto rounded-md border border-border">
                    <Table>
                      <TableHeader>
                        <TableRow>
                          {sec.table.headers.map((header) => (
                            <TableHead key={header} className="font-mono text-[13px] text-muted-foreground">
                              {header}
                            </TableHead>
                          ))}
                        </TableRow>
                      </TableHeader>
                      <TableBody>
                        {sec.table.rows.map((row) => (
                          <TableRow key={row.join("\u001f")}>
                            {row.map((cell, cellIdx) => (
                              <TableCell
                                key={sec.table?.headers[cellIdx] ?? cell}
                                className={cn(
                                  "text-sm whitespace-normal",
                                  cellIdx === 0 && "font-mono font-medium text-foreground",
                                )}
                              >
                                {cell}
                              </TableCell>
                            ))}
                          </TableRow>
                        ))}
                      </TableBody>
                    </Table>
                  </div>
                ) : null}
              </section>
            ))}

            <Separator />

            <nav className="grid grid-cols-1 gap-4 sm:grid-cols-2" aria-label={t("adjacentAria")}>
              {prevPage ? (
                <Link
                  to="/docs/$slug"
                  params={{ slug: prevPage.slug }}
                  className="flex flex-col gap-1 rounded-md border border-border bg-card p-4 no-underline transition-colors hover:border-input"
                >
                  <span className="inline-flex items-center gap-1.5 font-mono text-[13px] text-muted-foreground">
                    <ArrowLeftIcon size={13} aria-hidden="true" />
                    {t("previous")}
                  </span>
                  <span className="text-base font-medium text-foreground">{prevPage.title}</span>
                </Link>
              ) : (
                <div />
              )}

              {nextPage ? (
                <Link
                  to="/docs/$slug"
                  params={{ slug: nextPage.slug }}
                  className="flex flex-col items-end gap-1 rounded-md border border-border bg-card p-4 text-end no-underline transition-colors hover:border-input"
                >
                  <span className="inline-flex items-center gap-1.5 font-mono text-[13px] text-muted-foreground">
                    {t("next")}
                    <ArrowRightIcon size={13} aria-hidden="true" />
                  </span>
                  <span className="text-base font-medium text-foreground">{nextPage.title}</span>
                </Link>
              ) : null}
            </nav>
          </article>

          <aside
            className="hidden flex-col gap-1.5 xl:sticky xl:inset-bs-[calc(var(--nav-h)+28px)] xl:flex"
            aria-label={t("onThisPage")}
          >
            <p className="mbe-1.5 font-mono text-[13px] font-medium text-muted-foreground">{t("onThisPage")}</p>
            <div className="flex flex-col gap-0.5">
              {page.sections.map((sec) => {
                const isActive = currentSectionId === sec.id
                return (
                  <a
                    key={sec.id}
                    href={`#${sec.id}`}
                    aria-current={isActive ? "location" : undefined}
                    onClick={() => setActiveSectionId(sec.id)}
                    className={cn(
                      "flex items-center gap-2 rounded-md px-2.5 py-1.5 text-sm leading-snug no-underline transition-colors",
                      isActive
                        ? "bg-primary/10 font-medium text-primary"
                        : "text-muted-foreground hover:bg-surface/60 hover:text-foreground",
                    )}
                  >
                    <span
                      aria-hidden="true"
                      className={cn(
                        "size-1.5 shrink-0 rounded-full transition-colors",
                        isActive ? "bg-primary" : "bg-transparent",
                      )}
                    />
                    <span className="min-w-0 truncate">{sec.heading}</span>
                  </a>
                )
              })}
            </div>
          </aside>
        </div>
      </main>
      <Footer />
    </>
  )
}

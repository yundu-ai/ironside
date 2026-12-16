import { CaretDownIcon, ListIcon } from "@phosphor-icons/react"
import { Link } from "@tanstack/react-router"
import { cn } from "cn"
import { useEffect, useRef, useState } from "react"
import { useTranslation } from "react-i18next"

import { CompactLocaleButton, CompactThemeButton, LocaleSwitch, ThemeSwitch } from "@/components/site/controls"
import { Button } from "@/components/ui/button"
import { Separator } from "@/components/ui/separator"
import { Sheet, SheetContent, SheetHeader, SheetTitle, SheetTrigger } from "@/components/ui/sheet"

interface NavProps {
  currentPage?: "home" | "docs"
}

interface BrandMarkProps {
  className?: string
  animate?: boolean
}

export function BrandMark({ className, animate = false }: BrandMarkProps) {
  return (
    <svg
      className={cn("size-[0.95em] shrink-0 overflow-visible", animate && "iron-mark--animate", className)}
      viewBox="0 0 256 256"
      aria-hidden="true"
    >
      <path
        className="iron-mark__beam"
        fill="var(--foreground)"
        d="M24 24 H232 V68 H156 V188 H232 V232 H24 V188 H76 L100 164 V92 L76 68 H24 Z"
      />
      <path className="iron-mark__island" fill="var(--brand-rust)" d="M180 102 H232 V154 H180 Z" />
    </svg>
  )
}

export function Nav({ currentPage = "home" }: NavProps) {
  const { t } = useTranslation()
  const isDocs = currentPage === "docs"
  const anchor = (id: string) => (isDocs ? `/#${id}` : `#${id}`)
  const [megaOpen, setMegaOpen] = useState(false)
  const [sheetOpen, setSheetOpen] = useState(false)
  const timerRef = useRef<number | null>(null)

  useEffect(() => {
    function onKeyDown(e: KeyboardEvent) {
      if (e.key === "Escape") setMegaOpen(false)
    }
    window.addEventListener("keydown", onKeyDown)
    return () => window.removeEventListener("keydown", onKeyDown)
  }, [])

  function openMegaDelayed() {
    if (timerRef.current) window.clearTimeout(timerRef.current)
    timerRef.current = window.setTimeout(() => setMegaOpen(true), 150)
  }

  function closeMegaSoon() {
    if (timerRef.current) window.clearTimeout(timerRef.current)
    timerRef.current = window.setTimeout(() => setMegaOpen(false), 120)
  }

  const navWordCls =
    "relative inline-flex min-h-11 items-center gap-1.5 text-[15px] font-medium whitespace-nowrap text-muted-foreground no-underline transition-colors duration-150 hover:text-foreground after:absolute after:inset-x-0 after:inset-be-2 after:h-px after:origin-left after:scale-x-0 after:bg-foreground after:transition-transform after:duration-150 hover:after:scale-x-100"

  return (
    <header className="nav fixed inset-x-0 inset-bs-0 z-40 h-(--nav-h) border-be border-border bg-background/95 backdrop-blur-md">
      <div className="wrap relative flex h-full items-center justify-between gap-4">
        <a
          className="pointer-events-none absolute inset-bs-1/2 start-0 z-50 -translate-y-1/2 rounded-sm bg-primary px-4 py-2.5 text-sm font-medium text-primary-foreground no-underline opacity-0 focus-visible:pointer-events-auto focus-visible:opacity-100"
          href="#top"
        >
          {t("nav.skipToContent")}
        </a>

        <Link
          className="inline-flex min-h-11 shrink-0 items-center gap-2.5 text-xl font-medium tracking-tight text-foreground no-underline"
          to="/"
        >
          <BrandMark animate />
          <span>Ironside</span>
        </Link>

        <nav className="hidden items-center gap-5 lg:flex xl:gap-7" aria-label={t("nav.mainLabel")}>
          <div
            onMouseEnter={openMegaDelayed}
            onMouseLeave={closeMegaSoon}
            onFocus={() => setMegaOpen(true)}
            onBlur={(e) => {
              if (!e.currentTarget.contains(e.relatedTarget as Node | null)) {
                setMegaOpen(false)
              }
            }}
          >
            <a className={navWordCls} href={anchor("architecture")}>
              <span>{t("nav.architecture")}</span>
              <CaretDownIcon
                className={cn("size-3 transition-transform duration-150", megaOpen && "rotate-180")}
                weight="bold"
                aria-hidden="true"
              />
            </a>

            <div
              className={cn(
                "fixed inset-x-0 inset-bs-(--nav-h) border-be border-input bg-surface py-8 shadow-lg transition-[opacity,transform] duration-200",
                megaOpen
                  ? "pointer-events-auto translate-y-0 opacity-100"
                  : "pointer-events-none -translate-y-1.5 opacity-0",
              )}
              aria-label={t("nav.architectureSubmenu")}
            >
              <div className="wrap grid grid-cols-12 gap-6">
                <div className="col-span-3 flex flex-col gap-3">
                  <p className="text-[13px] font-medium text-muted-foreground">{t("nav.mega.coreHeading")}</p>
                  <Link
                    className="flex flex-col gap-0.5 py-1 text-[15px] font-medium text-foreground no-underline hover:text-primary"
                    to="/docs/$slug"
                    params={{ slug: "agent-kernel" }}
                    onClick={() => setMegaOpen(false)}
                  >
                    {t("nav.mega.agentKernelTitle")}
                    <span className="text-[13px] font-normal text-muted-foreground">
                      {t("nav.mega.agentKernelDesc")}
                    </span>
                  </Link>
                  <Link
                    className="flex flex-col gap-0.5 py-1 text-[15px] font-medium text-foreground no-underline hover:text-primary"
                    to="/docs/$slug"
                    params={{ slug: "reactivity" }}
                    onClick={() => setMegaOpen(false)}
                  >
                    {t("nav.mega.signalTitle")}
                    <span className="text-[13px] font-normal text-muted-foreground">{t("nav.mega.signalDesc")}</span>
                  </Link>
                  <Link
                    className="flex flex-col gap-0.5 py-1 text-[15px] font-medium text-foreground no-underline hover:text-primary"
                    to="/docs/$slug"
                    params={{ slug: "architecture" }}
                    onClick={() => setMegaOpen(false)}
                  >
                    {t("nav.mega.workspaceTitle")}
                    <span className="text-[13px] font-normal text-muted-foreground">{t("nav.mega.workspaceDesc")}</span>
                  </Link>
                  <Link
                    className="flex flex-col gap-0.5 py-1 text-[15px] font-medium text-foreground no-underline hover:text-primary"
                    to="/docs/$slug"
                    params={{ slug: "getting-started" }}
                    onClick={() => setMegaOpen(false)}
                  >
                    {t("nav.mega.quickStartTitle")}
                    <span className="text-[13px] font-normal text-muted-foreground">
                      {t("nav.mega.quickStartDesc")}
                    </span>
                  </Link>
                </div>

                <div className="col-span-3 flex flex-col gap-3">
                  <p className="text-[13px] font-medium text-muted-foreground">{t("nav.mega.renderingHeading")}</p>
                  <Link
                    className="flex flex-col gap-0.5 py-1 text-[15px] font-medium text-foreground no-underline hover:text-primary"
                    to="/docs/$slug"
                    params={{ slug: "backends" }}
                    onClick={() => setMegaOpen(false)}
                  >
                    {t("nav.mega.gpuTitle")}
                    <span className="text-[13px] font-normal text-muted-foreground">{t("nav.mega.gpuDesc")}</span>
                  </Link>
                  <Link
                    className="flex flex-col gap-0.5 py-1 text-[15px] font-medium text-foreground no-underline hover:text-primary"
                    to="/docs/$slug"
                    params={{ slug: "backends" }}
                    hash="native-island"
                    onClick={() => setMegaOpen(false)}
                  >
                    {t("nav.mega.islandTitle")}
                    <span className="text-[13px] font-normal text-muted-foreground">{t("nav.mega.islandDesc")}</span>
                  </Link>
                  <Link
                    className="flex flex-col gap-0.5 py-1 text-[15px] font-medium text-foreground no-underline hover:text-primary"
                    to="/docs/$slug"
                    params={{ slug: "backends" }}
                    hash="terminal-renderer"
                    onClick={() => setMegaOpen(false)}
                  >
                    {t("nav.mega.terminalTitle")}
                    <span className="text-[13px] font-normal text-muted-foreground">{t("nav.mega.terminalDesc")}</span>
                  </Link>
                </div>

                <div className="col-span-3 flex flex-col gap-3">
                  <p className="text-[13px] font-medium text-muted-foreground">{t("nav.mega.referenceHeading")}</p>
                  <Link
                    className="flex flex-col gap-0.5 py-1 text-[15px] font-medium text-foreground no-underline hover:text-primary"
                    to="/docs/$slug"
                    params={{ slug: "plugins" }}
                    onClick={() => setMegaOpen(false)}
                  >
                    {t("nav.mega.pluginsTitle")}
                    <span className="text-[13px] font-normal text-muted-foreground">{t("nav.mega.pluginsDesc")}</span>
                  </Link>
                  <Link
                    className="flex flex-col gap-0.5 py-1 text-[15px] font-medium text-foreground no-underline hover:text-primary"
                    to="/docs/$slug"
                    params={{ slug: "adrs" }}
                    onClick={() => setMegaOpen(false)}
                  >
                    {t("nav.mega.adrTitle")}
                    <span className="text-[13px] font-normal text-muted-foreground">{t("nav.mega.adrDesc")}</span>
                  </Link>
                  <Link
                    className="flex flex-col gap-0.5 py-1 text-[15px] font-medium text-foreground no-underline hover:text-primary"
                    to="/docs/$slug"
                    params={{ slug: "glossary" }}
                    onClick={() => setMegaOpen(false)}
                  >
                    {t("nav.mega.glossaryTitle")}
                    <span className="text-[13px] font-normal text-muted-foreground">{t("nav.mega.glossaryDesc")}</span>
                  </Link>
                </div>

                <Link
                  className="col-span-3 flex flex-col gap-3 rounded-md border border-border bg-background p-4 no-underline transition-[transform,border-color] duration-150 hover:-translate-y-0.5 hover:border-input"
                  to="/docs/$slug"
                  params={{ slug: "getting-started" }}
                  onClick={() => setMegaOpen(false)}
                >
                  <pre className="m-0 overflow-clip rounded-sm border border-border bg-code-bg p-3 font-mono text-xs leading-relaxed text-foreground">
                    <code>{`use ironside_ui::*;\nstruct App { n: Signal<usize> }\nWidgetNode::text(format!("{n}"))`}</code>
                  </pre>
                  <p className="text-lg font-medium text-foreground">{t("nav.mega.releaseTitle")}</p>
                  <p className="text-sm text-muted-foreground">{t("nav.mega.releaseDesc")}</p>
                </Link>
              </div>
            </div>
          </div>

          <a className={navWordCls} href={anchor("backends")}>
            {t("nav.backends")}
          </a>
          <a className={navWordCls} href={anchor("crates")}>
            {t("nav.crates")}
          </a>
          <a className={navWordCls} href={anchor("platforms")}>
            {t("nav.platforms")}
          </a>
          <Link
            className={cn(navWordCls, isDocs && "text-foreground after:h-0.5 after:scale-x-100 after:bg-primary")}
            to="/docs"
            aria-current={isDocs ? "page" : undefined}
          >
            {t("nav.docs")}
          </Link>
        </nav>

        <div className="flex items-center gap-2 sm:gap-2.5">
          {/* Desktop segmented preference controls */}
          <div className="hidden items-center gap-2 lg:flex">
            <LocaleSwitch />
            <ThemeSwitch />
          </div>

          <a
            className={cn(navWordCls, "hidden xl:inline-flex xl:ms-1")}
            href="https://github.com/yundu-ai/ironside"
            target="_blank"
            rel="noreferrer"
          >
            {t("nav.github")}
          </a>

          <Button
            size="sm"
            className="hidden lg:inline-flex xl:h-10 xl:px-5 xl:text-[15px]"
            render={<Link to="/docs" />}
            nativeButton={false}
          >
            {t("nav.readDocs")}
          </Button>

          {/* Compact 1-tap preference controls + drawer on mobile & tablet */}
          <div className="flex items-center gap-2 lg:hidden">
            <CompactLocaleButton />
            <CompactThemeButton />
            <Sheet open={sheetOpen} onOpenChange={setSheetOpen}>
              <SheetTrigger render={<Button variant="outline" size="icon" aria-label={t("nav.openMenu")} />}>
                <ListIcon aria-hidden="true" />
              </SheetTrigger>
              <SheetContent side="right" className="w-full bg-background p-6 sm:max-w-sm">
                <SheetHeader className="p-0">
                  <SheetTitle className="flex items-center gap-2.5 text-lg font-medium">
                    <BrandMark />
                    Ironside
                  </SheetTitle>
                </SheetHeader>
                <Separator />
                <div className="flex flex-1 flex-col gap-1 overflow-y-auto">
                  <a
                    className="flex min-h-14 items-center border-be border-border text-lg font-medium text-foreground no-underline"
                    href={anchor("architecture")}
                    onClick={() => setSheetOpen(false)}
                  >
                    {t("nav.architecture")}
                  </a>
                  <a
                    className="flex min-h-14 items-center border-be border-border text-lg font-medium text-foreground no-underline"
                    href={anchor("backends")}
                    onClick={() => setSheetOpen(false)}
                  >
                    {t("nav.backends")}
                  </a>
                  <a
                    className="flex min-h-14 items-center border-be border-border text-lg font-medium text-foreground no-underline"
                    href={anchor("crates")}
                    onClick={() => setSheetOpen(false)}
                  >
                    {t("nav.crates")}
                  </a>
                  <a
                    className="flex min-h-14 items-center border-be border-border text-lg font-medium text-foreground no-underline"
                    href={anchor("platforms")}
                    onClick={() => setSheetOpen(false)}
                  >
                    {t("nav.platforms")}
                  </a>
                  <Link
                    className="flex min-h-14 items-center border-be border-border text-lg font-medium text-foreground no-underline"
                    to="/docs"
                    onClick={() => setSheetOpen(false)}
                  >
                    {t("nav.documentation")}
                  </Link>
                  <a
                    className="flex min-h-14 items-center border-be border-border text-lg font-medium text-foreground no-underline"
                    href="https://github.com/yundu-ai/ironside"
                    target="_blank"
                    rel="noreferrer"
                    onClick={() => setSheetOpen(false)}
                  >
                    {t("nav.github")}
                  </a>

                  <div className="flex flex-col gap-4 pbs-5">
                    <div className="flex flex-col gap-2">
                      <span className="font-mono text-xs text-muted-foreground">{t("controls.languageLabel")}</span>
                      <LocaleSwitch showFullLabels className="w-full" />
                    </div>
                    <div className="flex flex-col gap-2">
                      <span className="font-mono text-xs text-muted-foreground">{t("controls.themeLabel")}</span>
                      <ThemeSwitch showLabels className="w-full" />
                    </div>
                  </div>
                </div>
                <Button
                  className="w-full"
                  render={<Link to="/docs" onClick={() => setSheetOpen(false)} />}
                  nativeButton={false}
                >
                  {t("nav.readDocs")}
                </Button>
              </SheetContent>
            </Sheet>
          </div>
        </div>
      </div>
    </header>
  )
}

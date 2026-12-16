import { ListIcon } from "@phosphor-icons/react"
import { Link } from "@tanstack/react-router"
import { cn } from "cn"
import { useState } from "react"
import { useTranslation } from "react-i18next"

import { CompactLocaleButton, LocaleSwitch } from "@/components/site/controls"
import { RollButton } from "@/components/site/roll-button"
import { Button } from "@/components/ui/button"
import { Separator } from "@/components/ui/separator"
import { Sheet, SheetContent, SheetHeader, SheetTitle, SheetTrigger } from "@/components/ui/sheet"

interface NavProps {
  currentPage?: "home" | "docs"
}

interface BrandMarkProps {
  className?: string
}

export function BrandMark({ className }: BrandMarkProps) {
  return (
    <img
      src="/favicon.svg"
      alt=""
      aria-hidden="true"
      width={28}
      height={28}
      decoding="async"
      className={cn("size-7 shrink-0 rounded-[18.75%] ring-1 ring-white/10", className)}
    />
  )
}

export function Nav({ currentPage = "home" }: NavProps) {
  const { t } = useTranslation()
  const isDocs = currentPage === "docs"
  const anchor = (id: string) => (isDocs ? `/#${id}` : `#${id}`)
  const [sheetOpen, setSheetOpen] = useState(false)

  const wordCls =
    "relative inline-flex min-h-10 items-center font-mono text-xs tracking-[0.12em] uppercase text-muted-foreground no-underline transition-colors duration-200 hover:text-foreground"

  return (
    <header className="nav fixed inset-x-0 top-0 z-40 h-(--nav-h) border-b border-border/70 bg-background/95">
      <div className="wrap relative flex h-full items-center justify-between gap-6">
        <a
          className="pointer-events-none absolute top-1/2 left-0 z-50 -translate-y-1/2 rounded-full bg-primary px-4 py-2 text-xs font-medium text-primary-foreground no-underline opacity-0 focus-visible:pointer-events-auto focus-visible:opacity-100"
          href="#top"
        >
          {t("nav.skipToContent")}
        </a>

        <Link
          className="inline-flex min-h-11 items-center gap-2.5 text-lg font-medium tracking-[-0.03em] text-foreground no-underline"
          to="/"
        >
          <BrandMark />
          <span>IRONSIDE</span>
        </Link>

        <nav className="hidden items-center gap-8 lg:flex" aria-label={t("nav.mainLabel")}>
          <a className={wordCls} href={anchor("vision")}>
            {t("nav.vision")}
          </a>
          <a className={wordCls} href={anchor("backends")}>
            {t("nav.subsystems")}
          </a>
          <a className={wordCls} href={anchor("spacefarer")}>
            {t("nav.spacefarer")}
          </a>
          <a className={wordCls} href={anchor("workspace")}>
            {t("nav.crates")}
          </a>
          <Link
            className={cn(wordCls, isDocs && "text-foreground")}
            to="/docs"
            aria-current={isDocs ? "page" : undefined}
          >
            {t("nav.docs")}
          </Link>
        </nav>

        <div className="flex items-center gap-3 sm:gap-4">
          <div className="hidden lg:flex">
            <LocaleSwitch />
          </div>
          <a
            className={cn(wordCls, "hidden xl:inline-flex")}
            href="https://github.com/yundu-ai/ironside"
            target="_blank"
            rel="noreferrer"
          >
            {t("nav.github")}
          </a>
          <div className="hidden sm:block">
            <RollButton label={t("nav.readDocs")} to="/docs" variant="primary" className="h-10 px-5 text-sm" />
          </div>

          <div className="flex items-center gap-2 lg:hidden">
            <CompactLocaleButton />
            <Sheet open={sheetOpen} onOpenChange={setSheetOpen}>
              <SheetTrigger render={<Button variant="outline" size="icon" aria-label={t("nav.openMenu")} />}>
                <ListIcon aria-hidden="true" />
              </SheetTrigger>
              <SheetContent side="right" className="w-full bg-background p-6 sm:max-w-sm">
                <SheetHeader className="p-0">
                  <SheetTitle className="flex items-center gap-2.5 text-lg font-medium">
                    <BrandMark />
                    IRONSIDE
                  </SheetTitle>
                </SheetHeader>
                <Separator />
                <div className="flex flex-1 flex-col gap-1 overflow-y-auto">
                  <a
                    className="flex min-h-14 items-center border-b border-border text-lg text-foreground no-underline"
                    href={anchor("vision")}
                    onClick={() => setSheetOpen(false)}
                  >
                    {t("nav.vision")}
                  </a>
                  <a
                    className="flex min-h-14 items-center border-b border-border text-lg text-foreground no-underline"
                    href={anchor("backends")}
                    onClick={() => setSheetOpen(false)}
                  >
                    {t("nav.subsystems")}
                  </a>
                  <a
                    className="flex min-h-14 items-center border-b border-border text-lg text-foreground no-underline"
                    href={anchor("spacefarer")}
                    onClick={() => setSheetOpen(false)}
                  >
                    {t("nav.spacefarer")}
                  </a>
                  <a
                    className="flex min-h-14 items-center border-b border-border text-lg text-foreground no-underline"
                    href={anchor("workspace")}
                    onClick={() => setSheetOpen(false)}
                  >
                    {t("nav.crates")}
                  </a>
                  <Link
                    className="flex min-h-14 items-center border-b border-border text-lg text-foreground no-underline"
                    to="/docs"
                    onClick={() => setSheetOpen(false)}
                  >
                    {t("nav.documentation")}
                  </Link>
                  <a
                    className="flex min-h-14 items-center border-b border-border text-lg text-foreground no-underline"
                    href="https://github.com/yundu-ai/ironside"
                    target="_blank"
                    rel="noreferrer"
                    onClick={() => setSheetOpen(false)}
                  >
                    {t("nav.github")}
                  </a>

                  <div className="flex flex-col gap-2 pt-5">
                    <span className="font-mono text-xs text-muted-foreground">{t("controls.languageLabel")}</span>
                    <LocaleSwitch showFullLabels className="w-full" />
                  </div>
                </div>
                <Button
                  className="w-full rounded-full"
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

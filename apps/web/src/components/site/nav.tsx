import { ListIcon } from "@phosphor-icons/react"
import { Link } from "@tanstack/react-router"
import { cn } from "cn"
import { useState } from "react"

import { RollButton } from "@/components/site/roll-button"
import { Button } from "@/components/ui/button"
import { Separator } from "@/components/ui/separator"
import { Sheet, SheetContent, SheetHeader, SheetTitle, SheetTrigger } from "@/components/ui/sheet"

interface NavProps {
  currentPage?: "home" | "docs"
}

export function BrandMark() {
  return (
    <svg className="size-3.5 shrink-0" viewBox="0 0 14 14" aria-hidden="true">
      <circle cx="3.5" cy="3.5" r="2.2" fill="var(--foreground)" />
      <circle cx="10.5" cy="3.5" r="2.2" fill="var(--primary)" />
      <circle cx="3.5" cy="10.5" r="2.2" fill="var(--foreground)" />
      <circle cx="10.5" cy="10.5" r="2.2" fill="var(--foreground)" />
    </svg>
  )
}

export function Nav({ currentPage = "home" }: NavProps) {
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
          Skip to content
        </a>

        <Link
          className="inline-flex min-h-11 items-center gap-2.5 text-lg font-medium tracking-[-0.03em] text-foreground no-underline"
          to="/"
        >
          <BrandMark />
          <span>IRONSIDE</span>
        </Link>

        <nav className="hidden items-center gap-8 lg:flex" aria-label="Main">
          <a className={wordCls} href={anchor("vision")}>
            Vision
          </a>
          <a className={wordCls} href={anchor("backends")}>
            Subsystems
          </a>
          <a className={wordCls} href={anchor("spacefarer")}>
            Spacefarer 3D
          </a>
          <a className={wordCls} href={anchor("workspace")}>
            Crates
          </a>
          <Link
            className={cn(wordCls, isDocs && "text-foreground")}
            to="/docs"
            aria-current={isDocs ? "page" : undefined}
          >
            Docs
          </Link>
        </nav>

        <div className="flex items-center gap-5">
          <a
            className={cn(wordCls, "hidden lg:inline-flex")}
            href="https://github.com/yundu-ai/ironside"
            target="_blank"
            rel="noreferrer"
          >
            GitHub
          </a>
          <div className="hidden sm:block">
            <RollButton label="Read the docs" to="/docs" variant="primary" className="h-10 px-5 text-sm" />
          </div>

          <div className="lg:hidden">
            <Sheet open={sheetOpen} onOpenChange={setSheetOpen}>
              <SheetTrigger render={<Button variant="outline" size="icon" aria-label="Open menu" />}>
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
                <div className="flex flex-1 flex-col gap-1">
                  <a
                    className="flex min-h-14 items-center border-b border-border text-lg text-foreground no-underline"
                    href={anchor("vision")}
                    onClick={() => setSheetOpen(false)}
                  >
                    Vision
                  </a>
                  <a
                    className="flex min-h-14 items-center border-b border-border text-lg text-foreground no-underline"
                    href={anchor("backends")}
                    onClick={() => setSheetOpen(false)}
                  >
                    Subsystems
                  </a>
                  <a
                    className="flex min-h-14 items-center border-b border-border text-lg text-foreground no-underline"
                    href={anchor("spacefarer")}
                    onClick={() => setSheetOpen(false)}
                  >
                    Spacefarer 3D
                  </a>
                  <a
                    className="flex min-h-14 items-center border-b border-border text-lg text-foreground no-underline"
                    href={anchor("workspace")}
                    onClick={() => setSheetOpen(false)}
                  >
                    Crates
                  </a>
                  <Link
                    className="flex min-h-14 items-center border-b border-border text-lg text-foreground no-underline"
                    to="/docs"
                    onClick={() => setSheetOpen(false)}
                  >
                    Documentation
                  </Link>
                </div>
                <Button
                  className="w-full rounded-full"
                  render={<Link to="/docs" onClick={() => setSheetOpen(false)} />}
                  nativeButton={false}
                >
                  Read the docs
                </Button>
              </SheetContent>
            </Sheet>
          </div>
        </div>
      </div>
    </header>
  )
}

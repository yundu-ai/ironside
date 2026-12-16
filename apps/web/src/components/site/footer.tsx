import { Link } from "@tanstack/react-router"

import { BrandMark } from "@/components/site/nav"
import { RollButton } from "@/components/site/roll-button"
import { Separator } from "@/components/ui/separator"

export function Footer() {
  return (
    <footer
      className="closing relative border-t border-border bg-stage py-24 lg:py-32"
      id="contact"
      aria-labelledby="close-h"
    >
      <div className="wrap flex flex-col justify-between gap-20">
        <div className="flex flex-col gap-8">
          <div className="flex flex-col gap-3">
            <span className="font-mono text-xs tracking-[0.16em] text-primary">IRONSIDE · v0.3.1</span>
            <h2
              id="close-h"
              className="text-[clamp(40px,5vw+14px,88px)] leading-[0.96] font-normal tracking-[-0.045em] text-foreground"
            >
              Build native Rust apps
            </h2>
            <p className="font-mono text-xs text-muted-foreground">Apache License 2.0 · Rust 1.85 · Edition 2024</p>
          </div>
          <RollButton label="Read the docs" to="/docs" variant="xl" />
        </div>

        <div className="flex flex-col gap-8">
          <div className="grid grid-cols-2 gap-6 lg:grid-cols-12">
            <div className="col-span-2 flex flex-col gap-3 lg:col-span-4">
              <Link
                className="inline-flex items-center gap-3 text-3xl leading-none font-normal tracking-[-0.03em] text-foreground no-underline"
                to="/"
              >
                <BrandMark />
                <span>IRONSIDE</span>
              </Link>
              <p className="max-w-[30ch] text-sm text-muted-foreground">
                Rust-first cross-platform UI framework with wgpu, Native View Islands and Terminal backends.
              </p>
            </div>

            <div className="flex flex-col gap-3 lg:col-span-2">
              <h3 className="font-mono text-xs tracking-wider text-muted-foreground uppercase">Architecture</h3>
              <ul className="m-0 flex list-none flex-col gap-2 p-0 text-sm">
                <li>
                  <a className="text-foreground/85 no-underline hover:text-primary" href="/#vision">
                    Vision
                  </a>
                </li>
                <li>
                  <a className="text-foreground/85 no-underline hover:text-primary" href="/#spacefarer">
                    Spacefarer 3D
                  </a>
                </li>
                <li>
                  <a className="text-foreground/85 no-underline hover:text-primary" href="/#workspace">
                    Workspace crates
                  </a>
                </li>
              </ul>
            </div>

            <div className="flex flex-col gap-3 lg:col-span-2">
              <h3 className="font-mono text-xs tracking-wider text-muted-foreground uppercase">Backends</h3>
              <ul className="m-0 flex list-none flex-col gap-2 p-0 text-sm">
                <li>
                  <Link
                    className="text-foreground/85 no-underline hover:text-primary"
                    to="/docs/$slug"
                    params={{ slug: "backends" }}
                  >
                    GPU &amp; Shaders
                  </Link>
                </li>
                <li>
                  <Link
                    className="text-foreground/85 no-underline hover:text-primary"
                    to="/docs/$slug"
                    params={{ slug: "backends" }}
                    hash="native-island"
                  >
                    Native Island
                  </Link>
                </li>
                <li>
                  <Link
                    className="text-foreground/85 no-underline hover:text-primary"
                    to="/docs/$slug"
                    params={{ slug: "backends" }}
                    hash="terminal-renderer"
                  >
                    Terminal Cell
                  </Link>
                </li>
              </ul>
            </div>

            <div className="flex flex-col gap-3 lg:col-span-2">
              <h3 className="font-mono text-xs tracking-wider text-muted-foreground uppercase">Documentation</h3>
              <ul className="m-0 flex list-none flex-col gap-2 p-0 text-sm">
                <li>
                  <Link className="text-foreground/85 no-underline hover:text-primary" to="/docs">
                    Docs hub
                  </Link>
                </li>
                <li>
                  <Link
                    className="text-foreground/85 no-underline hover:text-primary"
                    to="/docs/$slug"
                    params={{ slug: "getting-started" }}
                  >
                    Quick start
                  </Link>
                </li>
                <li>
                  <Link
                    className="text-foreground/85 no-underline hover:text-primary"
                    to="/docs/$slug"
                    params={{ slug: "adrs" }}
                  >
                    ADR archive
                  </Link>
                </li>
              </ul>
            </div>

            <div className="flex flex-col gap-3 lg:col-span-2">
              <h3 className="font-mono text-xs tracking-wider text-muted-foreground uppercase">Project</h3>
              <ul className="m-0 flex list-none flex-col gap-2 p-0 text-sm">
                <li>
                  <a
                    className="text-foreground/85 no-underline hover:text-primary"
                    href="https://github.com/yundu-ai/ironside"
                    target="_blank"
                    rel="noreferrer"
                  >
                    GitHub repository
                  </a>
                </li>
                <li>
                  <Link
                    className="text-foreground/85 no-underline hover:text-primary"
                    to="/docs/$slug"
                    params={{ slug: "glossary" }}
                  >
                    Glossary
                  </Link>
                </li>
                <li>
                  <Link
                    className="text-foreground/85 no-underline hover:text-primary"
                    to="/docs/$slug"
                    params={{ slug: "release" }}
                  >
                    Quality gates
                  </Link>
                </li>
              </ul>
            </div>
          </div>

          <Separator />

          <div className="flex flex-wrap items-center justify-between gap-3 font-mono text-xs text-muted-foreground">
            <span>&copy; 2026 Ironside · Apache License 2.0</span>
            <span>Product names and logos are trademarks of their owners</span>
          </div>
        </div>
      </div>
    </footer>
  )
}

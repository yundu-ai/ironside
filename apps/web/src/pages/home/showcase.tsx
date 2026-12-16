import { useGSAP } from "@gsap/react"
import { ArrowUpRightIcon } from "@phosphor-icons/react"
import { Link } from "@tanstack/react-router"
import { cn } from "cn"
import gsap from "gsap"
import { ScrollTrigger } from "gsap/ScrollTrigger"
import { useRef } from "react"

import HELLO_WORLD_FULL from "./bakends/hello-world-full.rs?raw"

gsap.registerPlugin(useGSAP, ScrollTrigger)

function GpuStudioVisual() {
  return (
    <div className="relative size-full overflow-hidden bg-[#07090e] transition-transform duration-700 ease-out group-hover:scale-[1.04]">
      <div className="absolute inset-0 bg-[radial-gradient(64%_72%_at_26%_28%,rgba(166,184,210,0.34),transparent_62%),radial-gradient(58%_68%_at_76%_72%,rgba(255,74,31,0.38),transparent_64%),radial-gradient(90%_90%_at_50%_50%,rgba(28,36,52,0.7),#06070a)]" />
      <svg viewBox="0 0 640 400" className="relative size-full" aria-hidden="true">
        <defs>
          <linearGradient id="chromeBand" x1="0%" y1="0%" x2="100%" y2="100%">
            <stop offset="0%" stopColor="#d8e2f0" stopOpacity="0.88" />
            <stop offset="45%" stopColor="#48566b" stopOpacity="0.55" />
            <stop offset="78%" stopColor="#ff4a1f" stopOpacity="0.72" />
            <stop offset="100%" stopColor="#141821" stopOpacity="0.3" />
          </linearGradient>
        </defs>
        <path
          d="M-40 310 C120 120 260 390 430 160 C530 30 610 150 690 80"
          fill="none"
          stroke="url(#chromeBand)"
          strokeWidth="54"
          strokeLinecap="round"
          opacity="0.82"
        />
        <path
          d="M-30 250 C140 80 280 340 460 120 C550 10 620 120 690 50"
          fill="none"
          stroke="#eff4fc"
          strokeWidth="1.5"
          opacity="0.55"
        />
        <path
          d="M-20 355 C160 185 310 410 490 215 C580 110 630 185 690 135"
          fill="none"
          stroke="#ff5e36"
          strokeWidth="1.2"
          opacity="0.65"
        />
      </svg>
      <div className="absolute right-6 bottom-5 font-mono text-xs tracking-wider text-foreground/65">
        WGSL · SLANG · SPIR-V · NAGA
      </div>
    </div>
  )
}

function NativeIslandVisual() {
  return (
    <div className="relative flex size-full items-center justify-center overflow-hidden bg-[#080a0f] transition-transform duration-700 ease-out group-hover:scale-[1.04]">
      <div className="absolute inset-0 bg-[radial-gradient(60%_70%_at_70%_25%,rgba(140,168,205,0.22),transparent_62%),radial-gradient(50%_60%_at_25%_80%,rgba(255,74,31,0.22),transparent_65%)]" />
      <svg viewBox="0 0 640 400" className="relative size-full" aria-hidden="true">
        <g transform="translate(320 200) rotate(-14)">
          <rect
            x="-170"
            y="-92"
            width="340"
            height="184"
            rx="14"
            fill="#11151d"
            stroke="#424e61"
            strokeWidth="1.2"
            transform="translate(-44 -34)"
            opacity="0.72"
          />
          <rect
            x="-170"
            y="-92"
            width="340"
            height="184"
            rx="14"
            fill="#171d28"
            stroke="#687890"
            strokeWidth="1.2"
            transform="translate(-14 -10)"
            opacity="0.86"
          />
          <rect
            x="-170"
            y="-92"
            width="340"
            height="184"
            rx="14"
            fill="#1d2432"
            stroke="#ff4a1f"
            strokeWidth="1.6"
            transform="translate(18 16)"
          />
          <text x="-132" y="-32" fill="#ff6b47" fontFamily="IBM Plex Mono, monospace" fontSize="13">
            Z-ORDER NATIVE ISLAND SLOT
          </text>
          <text x="-132" y="4" fill="#f2f4f8" fontFamily="DM Sans, sans-serif" fontSize="24">
            AppKit · Win32 · UIKit
          </text>
          <text x="-132" y="38" fill="#95a0b2" fontFamily="IBM Plex Mono, monospace" fontSize="12">
            Taffy clipped bounds · HiDPI surface bridge
          </text>
        </g>
      </svg>
    </div>
  )
}

function TerminalCellVisual() {
  return (
    <div className="relative flex size-full flex-col justify-between overflow-hidden bg-[#06070a] p-7 font-mono transition-transform duration-700 ease-out group-hover:scale-[1.04] sm:p-9">
      <div className="absolute inset-0 bg-[radial-gradient(65%_65%_at_80%_20%,rgba(255,74,31,0.18),transparent_60%),linear-gradient(to_right,rgba(242,244,248,0.04)_1px,transparent_1px),linear-gradient(to_bottom,rgba(242,244,248,0.04)_1px,transparent_1px)] bg-[size:100%_100%,28px_28px,28px_28px]" />
      <div className="relative flex items-center justify-between text-xs text-muted-foreground">
        <span>ironside-render-terminal</span>
        <span className="text-primary">CellBuffer · 120x36</span>
      </div>
      <div className="relative grid grid-cols-6 gap-2.5 py-4">
        {Array.from({ length: 18 }, (_, i) => (
          <div
            key={i}
            className={cn(
              "flex h-11 items-center justify-center rounded-sm border text-xs",
              i === 4 || i === 10 || i === 14
                ? "border-primary/70 bg-primary/15 text-primary"
                : "border-border/80 bg-surface/65 text-foreground/75",
            )}
          >
            {
              [
                "0x",
                "FF",
                "TUI",
                "U+",
                "80",
                "24",
                "CELL",
                "DIFF",
                "ANSI",
                "RAW",
                "SYNC",
                "UTF8",
                "BOX",
                "ROW",
                "COL",
                "KEY",
                "BUF",
                "OUT",
              ][i]
            }
          </div>
        ))}
      </div>
      <div className="relative flex items-center justify-between text-xs text-muted-foreground">
        <span>crossterm differential flush</span>
        <span>unicode-width</span>
      </div>
    </div>
  )
}

interface ShowcaseItem {
  id: string
  meta: string
  title: string
  slug: string
  kind: "gpu" | "island" | "terminal" | "rust"
  staggerRight?: boolean
}

const ITEMS: ShowcaseItem[] = [
  {
    id: "gpu",
    meta: "LAYER 04 · WGPU · WGSL & SLANG · SPIR-V",
    title: "Hardware GPU Surface",
    slug: "backends",
    kind: "gpu",
  },
  {
    id: "island",
    meta: "LAYER 04 · APPKIT · WIN32 · WAYLAND · UIKIT",
    title: "Native View Island",
    slug: "backends",
    kind: "island",
    staggerRight: true,
  },
  {
    id: "terminal",
    meta: "LAYER 04 · CROSSTERM · CELLBUFFER · UNICODE-WIDTH",
    title: "First-Class Terminal Cell",
    slug: "backends",
    kind: "terminal",
  },
  {
    id: "rust",
    meta: "LAYER 01 · ZERO-DEP SIGNAL · RUST EDITION 2024",
    title: "Typed Rust Components",
    slug: "reactivity",
    kind: "rust",
    staggerRight: true,
  },
]

export function Showcase() {
  const sectionRef = useRef<HTMLElement>(null)

  useGSAP(
    () => {
      const mm = gsap.matchMedia()
      mm.add("(prefers-reduced-motion: no-preference)", () => {
        gsap.from(".sc-head-line", {
          yPercent: 110,
          duration: 0.9,
          stagger: 0.08,
          ease: "power4.out",
          scrollTrigger: {
            trigger: sectionRef.current,
            start: "top 80%",
            once: true,
          },
        })

        gsap.set(".sc-card", { y: 36, autoAlpha: 0 })
        ScrollTrigger.batch(".sc-card", {
          start: "top 88%",
          once: true,
          onEnter: (batch) => {
            gsap.to(batch, {
              y: 0,
              autoAlpha: 1,
              duration: 0.78,
              stagger: 0.12,
              ease: "power3.out",
              overwrite: true,
            })
          },
        })
      })
      return () => mm.revert()
    },
    { scope: sectionRef },
  )

  return (
    <section ref={sectionRef} id="backends" className="relative bg-background py-24 sm:py-32" aria-labelledby="sc-h">
      <div className="wrap flex flex-col gap-16">
        <div className="grid grid-cols-12 items-end gap-6">
          <div className="col-span-12 lg:col-span-7">
            <h2
              id="sc-h"
              className="text-[clamp(40px,5.2vw+14px,92px)] leading-[0.96] font-normal tracking-[-0.045em] text-foreground"
            >
              <span className="block overflow-hidden pb-1">
                <span className="sc-head-line block">Core Subsystems</span>
              </span>
            </h2>
          </div>
          <div className="col-span-12 lg:col-span-4 lg:col-start-9">
            <p className="font-mono text-xs leading-relaxed tracking-wider text-muted-foreground uppercase">
              A modular rendering engine designed for zero-overhead desktop, mobile and terminal applications.
            </p>
          </div>
        </div>

        <div className="grid grid-cols-1 gap-x-8 gap-y-16 lg:grid-cols-2 lg:gap-y-20">
          {ITEMS.map((item) => (
            <div key={item.id} className={cn(item.staggerRight && "lg:mt-16")}>
              <Link
                to="/docs/$slug"
                params={{ slug: item.slug }}
                data-cursor="OPEN"
                className="sc-card group flex flex-col gap-5 no-underline"
              >
                <div className="relative aspect-[16/10] w-full overflow-hidden rounded-2xl border border-border/80 bg-stage">
                  {item.kind === "gpu" ? <GpuStudioVisual /> : null}
                  {item.kind === "island" ? <NativeIslandVisual /> : null}
                  {item.kind === "terminal" ? <TerminalCellVisual /> : null}
                  {item.kind === "rust" ? (
                    <div className="flex size-full flex-col justify-between bg-[radial-gradient(68%_78%_at_75%_25%,rgba(255,74,31,0.14),transparent_62%),radial-gradient(70%_80%_at_18%_82%,rgba(120,145,178,0.14),transparent_68%),#090b0f] p-7 transition-transform duration-700 ease-out group-hover:scale-[1.03] sm:p-10">
                      <div className="flex items-center justify-between font-mono text-xs text-muted-foreground">
                        <span>crates/ui/examples/hello-world.rs</span>
                        <span className="text-primary">Rust 1.85</span>
                      </div>
                      <pre className="m-0 overflow-hidden font-mono text-[13px] leading-relaxed text-foreground/92 sm:text-sm">
                        <code>{HELLO_WORLD_FULL}</code>
                      </pre>
                    </div>
                  ) : null}
                </div>

                <div className="flex items-end justify-between gap-4 px-1">
                  <div className="flex flex-col gap-1.5">
                    <span className="font-mono text-[11px] tracking-[0.14em] text-muted-foreground uppercase">
                      {item.meta}
                    </span>
                    <h3 className="text-[clamp(24px,1.6vw+14px,34px)] leading-tight font-normal tracking-[-0.03em] text-foreground transition-colors duration-300 group-hover:text-primary">
                      {item.title}
                    </h3>
                  </div>
                  <span className="flex size-10 shrink-0 items-center justify-center rounded-full border border-border text-foreground transition-[background-color,border-color,color,transform] duration-300 group-hover:translate-x-0.5 group-hover:-translate-y-0.5 group-hover:border-primary group-hover:bg-primary group-hover:text-primary-foreground">
                    <ArrowUpRightIcon size={18} aria-hidden="true" />
                  </span>
                </div>
              </Link>
            </div>
          ))}
        </div>
      </div>
    </section>
  )
}

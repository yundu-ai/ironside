import { useGSAP } from "@gsap/react"
import { ArrowRightIcon, CheckIcon, CopyIcon } from "@phosphor-icons/react"
import { Link } from "@tanstack/react-router"
import { cn } from "cn"
import gsap from "gsap"
import { ScrollTrigger } from "gsap/ScrollTrigger"
import { useRef, useState } from "react"

import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { copyTextToClipboard } from "@/lib/clipboard"

gsap.registerPlugin(useGSAP, ScrollTrigger)

const CRATES = [
  { name: "ironside-reactivity", layer: "L1", summary: "Zero-dep Signal & Observer kernel", scope: "crates.io" },
  {
    name: "ironside-core",
    layer: "L2",
    summary: "Pure types, geometry, styles, Semantic Tree, RenderScene & a11y",
    scope: "crates.io",
  },
  {
    name: "ironside-kernel",
    layer: "L3",
    summary: "Sans-I/O headless deterministic Agent Kernel & Action pipeline",
    scope: "crates.io",
  },
  {
    name: "ironside-engine",
    layer: "L3",
    summary: "Runtime reconciliation, Taffy layout, Hit Test, SceneBuilder & memory renderer",
    scope: "crates.io",
  },
  {
    name: "ironside-platform",
    layer: "L4",
    summary: "winit window host, surface & AppKit/Win32 Native View Island",
    scope: "crates.io",
  },
  {
    name: "ironside-render-gpu",
    layer: "L4",
    summary: "wgpu + cosmic-text GPU pipeline & WGSL/Slang shaders",
    scope: "crates.io",
  },
  {
    name: "ironside-render-terminal",
    layer: "L4",
    summary: "First-class crossterm CellBuffer & unicode-width TUI backend",
    scope: "crates.io",
  },
  {
    name: "ironside-plugins",
    layer: "L4",
    summary: "Formal plugin API, manifest parser & capability runtime",
    scope: "workspace",
  },
  {
    name: "ironside-protocol",
    layer: "L4",
    summary: "JSON Schema 2020-12, JSON-RPC 2.0 / MCP adapter & headless CLI",
    scope: "crates.io",
  },
  {
    name: "ironside-ui",
    layer: "L5",
    summary: "DesktopHost, mobile AppController & shared TodoApp examples",
    scope: "workspace",
  },
]

const PLATFORMS = [
  { name: "Windows", renderer: "GPU (wgpu) / Win32 Native" },
  { name: "macOS", renderer: "GPU (wgpu) / AppKit Island" },
  { name: "Linux", renderer: "GPU (wgpu) / Wayland & X11" },
  { name: "Android", renderer: "GPU (wgpu) / Android Views" },
  { name: "iOS", renderer: "GPU (wgpu) / UIKit" },
  { name: "HarmonyOS", renderer: "GPU (wgpu) / ArkUI" },
  { name: "Terminal", renderer: "Terminal Cell (crossterm)" },
]

const RUNNABLE = [
  { label: "Desktop GPU Todo", cmd: "cargo run -p ironside-ui --example todo-list-gpu" },
  { label: "Terminal Cell Todo", cmd: "cargo run -p ironside-ui --example todo-list" },
  { label: "macOS Native Island", cmd: "cargo run -p ironside-ui --example native-island-macos" },
  { label: "Minimal Hello World", cmd: "cargo run -p ironside-ui --example hello-world" },
]

const PLATFORM_ICONS = [
  { name: "Rust", src: "/icons/rust.svg" },
  { name: "Windows", src: "/icons/windows.svg" },
  { name: "Apple", src: "/icons/apple.svg" },
  { name: "Linux", src: "/icons/linux-tux.svg" },
  { name: "Android", src: "/icons/android.svg" },
  { name: "Vulkan", src: "/icons/vulkan.svg" },
]

const FAQ_ITEMS = [
  {
    q: "Does Ironside embed a WebView or CSS engine?",
    a: "No. Layout runs natively in Rust via Taffy, GPU surfaces draw through wgpu and cosmic-text, and terminal interfaces write directly to crossterm.",
  },
  {
    q: "Can Layer 1 ironside-reactivity run independently?",
    a: "Yes. Layer 1 carries zero external or workspace dependencies and publishes independently on crates.io.",
  },
  {
    q: "What is the current platform status at v0.3.1?",
    a: "All seven target platforms are Experimental. Desktop GPU, macOS AppKit Native Island, headless memory tests and Terminal examples run locally today.",
  },
]

export function WorkspaceIndex() {
  const rootRef = useRef<HTMLElement>(null)
  const [layer, setLayer] = useState("ALL")
  const [copiedCmd, setCopiedCmd] = useState<string | null>(null)

  useGSAP(
    () => {
      const mm = gsap.matchMedia()
      mm.add("(prefers-reduced-motion: no-preference)", () => {
        gsap.set(".ws-reveal", { y: 26, autoAlpha: 0 })
        ScrollTrigger.batch(".ws-reveal", {
          start: "top 88%",
          once: true,
          onEnter: (batch) => {
            gsap.to(batch, {
              y: 0,
              autoAlpha: 1,
              duration: 0.72,
              stagger: 0.05,
              ease: "power3.out",
              overwrite: true,
            })
          },
        })
      })
      return () => mm.revert()
    },
    { scope: rootRef },
  )

  async function onCopy(cmd: string) {
    const ok = await copyTextToClipboard(cmd)
    if (!ok) return
    setCopiedCmd(cmd)
    window.setTimeout(() => setCopiedCmd((cur) => (cur === cmd ? null : cur)), 1600)
  }

  return (
    <section ref={rootRef} id="workspace" className="relative bg-background py-28 sm:py-36" aria-labelledby="ws-h">
      <div className="wrap flex flex-col gap-28">
        <div className="flex flex-col gap-10">
          <div className="flex flex-col items-start justify-between gap-6 lg:flex-row lg:items-end">
            <div className="flex flex-col gap-3">
              <span className="font-mono text-xs tracking-[0.16em] text-primary">FIVE-LAYER WORKSPACE</span>
              <h2
                id="ws-h"
                className="text-[clamp(36px,4.2vw+14px,74px)] leading-[0.98] font-normal tracking-[-0.04em]"
              >
                Ten crates, strict top-down flow
              </h2>
            </div>

            <div className="flex flex-wrap items-center gap-2">
              {["ALL", "L1", "L2", "L3", "L4", "L5"].map((id) => (
                <button
                  key={id}
                  type="button"
                  onClick={() => setLayer(id)}
                  className={cn(
                    "min-h-9 cursor-pointer rounded-full border px-4 font-mono text-xs transition-colors",
                    layer === id
                      ? "border-foreground bg-foreground text-background"
                      : "border-border bg-transparent text-muted-foreground hover:border-input hover:text-foreground",
                  )}
                >
                  {id}
                </button>
              ))}
            </div>
          </div>

          <ul className="m-0 flex list-none flex-col divide-y divide-border border-y border-border p-0">
            {CRATES.map((crate) => {
              const muted = layer !== "ALL" && crate.layer !== layer
              return (
                <li
                  key={crate.name}
                  className={cn(
                    "ws-reveal grid grid-cols-12 items-baseline gap-4 py-5 transition-opacity duration-200",
                    muted && "opacity-25",
                  )}
                >
                  <span className="col-span-2 font-mono text-xs text-primary sm:col-span-1">{crate.layer}</span>
                  <span className="col-span-10 font-mono text-base font-medium text-foreground sm:col-span-4">
                    {crate.name}
                  </span>
                  <span className="col-span-12 text-sm leading-relaxed text-muted-foreground sm:col-span-5">
                    {crate.summary}
                  </span>
                  <span className="col-span-12 flex sm:col-span-2 sm:justify-end">
                    <Badge variant={crate.scope === "crates.io" ? "accent" : "secondary"}>{crate.scope}</Badge>
                  </span>
                </li>
              )
            })}
          </ul>
        </div>

        <div id="platforms" className="grid grid-cols-12 items-start gap-10">
          <div className="col-span-12 flex flex-col items-start gap-6 lg:col-span-5">
            <span className="font-mono text-xs tracking-[0.16em] text-primary">TARGET PLATFORMS · v0.3.1</span>
            <h2 className="text-[clamp(32px,3.2vw+14px,58px)] leading-[1.02] font-normal tracking-[-0.04em]">
              Run locally in one command
            </h2>
            <p className="max-w-[40ch] text-base leading-relaxed text-muted-foreground">
              Every target ships from one Cargo workspace on Rust 1.85 and Edition 2024. All seven platforms are
              Experimental at v0.3.1.
            </p>

            <div className="flex flex-wrap items-center gap-2.5">
              {PLATFORM_ICONS.map((icon) => (
                <span key={icon.name} className="flex size-10 items-center justify-center rounded-md bg-[#eef1f4] p-2">
                  <img
                    src={icon.src}
                    alt={icon.name}
                    className="max-h-full max-w-full object-contain"
                    width={22}
                    height={22}
                    loading="lazy"
                  />
                </span>
              ))}
            </div>

            <div className="flex w-full flex-col overflow-hidden rounded-xl border border-border bg-stage">
              <div className="flex items-center justify-between border-b border-border px-4 py-2.5 font-mono text-xs text-muted-foreground">
                <span>Workspace examples</span>
                <span>Apache-2.0</span>
              </div>
              <div className="flex flex-col divide-y divide-border/70">
                {RUNNABLE.map((item) => {
                  const copied = copiedCmd === item.cmd
                  return (
                    <div key={item.cmd} className="flex items-center justify-between gap-3 px-4 py-3">
                      <div className="flex min-w-0 flex-col gap-0.5">
                        <span className="text-xs text-muted-foreground">{item.label}</span>
                        <code className="overflow-x-auto font-mono text-[13px] text-foreground">{item.cmd}</code>
                      </div>
                      <Button
                        type="button"
                        variant="ghost"
                        size="sm"
                        onClick={() => onCopy(item.cmd)}
                        aria-label={`Copy ${item.label}`}
                      >
                        {copied ? (
                          <>
                            <CheckIcon data-icon="inline-start" aria-hidden="true" />
                            <span>Copied</span>
                          </>
                        ) : (
                          <>
                            <CopyIcon data-icon="inline-start" aria-hidden="true" />
                            <span>Copy</span>
                          </>
                        )}
                      </Button>
                    </div>
                  )
                })}
              </div>
            </div>
          </div>

          <div className="col-span-12 flex flex-col gap-12 lg:col-span-6 lg:col-start-7">
            <ul className="m-0 flex list-none flex-col divide-y divide-border border-y border-border p-0">
              {PLATFORMS.map((plat) => (
                <li key={plat.name} className="ws-reveal flex items-center justify-between gap-4 py-4">
                  <span className="text-lg font-normal text-foreground">{plat.name}</span>
                  <span className="font-mono text-sm text-muted-foreground">{plat.renderer}</span>
                </li>
              ))}
            </ul>

            <div id="faq" className="flex flex-col divide-y divide-border border-y border-border">
              {FAQ_ITEMS.map((item) => (
                <div key={item.q} className="ws-reveal flex flex-col gap-2 py-5">
                  <h3 className="text-lg font-normal text-foreground">{item.q}</h3>
                  <p className="text-sm leading-relaxed text-muted-foreground">{item.a}</p>
                </div>
              ))}
            </div>

            <Link className="iron-link w-fit" to="/docs/$slug" params={{ slug: "adrs" }}>
              <span>Browse ADR-001 through ADR-012 and release gates</span>
              <ArrowRightIcon className="iron-arrow size-4" aria-hidden="true" />
            </Link>
          </div>
        </div>
      </div>
    </section>
  )
}

import { useGSAP } from "@gsap/react"
import { CheckIcon, PauseIcon, PlayIcon } from "@phosphor-icons/react"
import { cn } from "cn"
import { gsap } from "gsap"
import { ScrollTrigger } from "gsap/ScrollTrigger"
import { useRef, useState } from "react"
import { useTranslation } from "react-i18next"

import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { Card, CardAction, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card"
import { Switch } from "@/components/ui/switch"

import HELLO_WORLD_FULL from "./hello-world-full.rs?raw"

gsap.registerPlugin(useGSAP, ScrollTrigger)

const INITIAL_SWITCHES: Record<string, boolean> = {
  appkit: true,
  win32: true,
  "plugin-ui": true,
  a11y: false,
}

export function BackendsGridSection() {
  const { t } = useTranslation()
  const sectionRef = useRef<HTMLElement>(null)
  const [pulsePaused, setPulsePaused] = useState(false)
  const [switches, setSwitches] = useState<Record<string, boolean>>(INITIAL_SWITCHES)

  const shaderPipeline = t("backends.shaderPipeline", { returnObjects: true })
  const capabilityToggles = t("backends.capabilityToggles", { returnObjects: true })
  const releaseGates = t("backends.releaseGates", { returnObjects: true })

  useGSAP(
    () => {
      const mm = gsap.matchMedia()
      mm.add("(prefers-reduced-motion: no-preference)", () => {
        gsap.from(".bk-head", {
          y: 34,
          autoAlpha: 0,
          duration: 0.85,
          stagger: 0.08,
          ease: "power3.out",
          scrollTrigger: {
            trigger: sectionRef.current,
            start: "top 80%",
            once: true,
          },
        })

        gsap.set(".bk-card", { y: 42, autoAlpha: 0 })
        ScrollTrigger.batch(".bk-card", {
          start: "top 85%",
          once: true,
          onEnter: (batch) => {
            gsap.to(batch, {
              y: 0,
              autoAlpha: 1,
              duration: 0.8,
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

  const activeCount = Object.values(switches).filter(Boolean).length

  return (
    <section
      ref={sectionRef}
      className="relative z-10 border-bs border-border/70 bg-background/86 py-24 backdrop-blur-md lg:py-32"
      id="backends"
      aria-labelledby="backends-h"
    >
      <div className="wrap flex flex-col gap-12">
        <div className="flex flex-col gap-3">
          <span className="bk-head font-mono text-[13px] text-primary">{t("backends.eyebrow")}</span>
          <h2
            id="backends-h"
            className="bk-head text-[clamp(30px,2.2vw+20px,50px)] leading-[1.08] font-medium tracking-[-0.03em]"
          >
            {t("backends.titleMain")} <span className="text-muted-foreground">{t("backends.titleMuted")}</span>
          </h2>
        </div>

        <div className="grid grid-cols-1 gap-6 lg:grid-cols-2">
          <Card className="bk-card flex flex-col justify-between gap-0 rounded-lg border border-border bg-stage/95 py-0 ring-0 transition-colors hover:border-input">
            <CardHeader className="px-7 pbs-7 pbe-5">
              <CardTitle className="text-[20px] font-medium">{t("backends.card1Title")}</CardTitle>
              <CardDescription className="text-base text-muted-foreground">{t("backends.card1Desc")}</CardDescription>
              <CardAction>
                <Button
                  type="button"
                  variant="outline"
                  size="icon-sm"
                  className="rounded-full"
                  onClick={() => setPulsePaused((p) => !p)}
                  aria-pressed={pulsePaused}
                  aria-label={pulsePaused ? t("backends.resumeDiagram") : t("backends.pauseDiagram")}
                >
                  {pulsePaused ? (
                    <PlayIcon weight="fill" aria-hidden="true" />
                  ) : (
                    <PauseIcon weight="fill" aria-hidden="true" />
                  )}
                </Button>
              </CardAction>
            </CardHeader>
            <CardContent className="mbs-auto flex flex-col gap-4 border-bs border-border bg-code-bg p-6">
              <div className={cn("w-full", pulsePaused && "is-paused")}>
                <svg viewBox="0 0 560 190" className="w-full" role="img" aria-label={t("backends.diagramAriaLabel")}>
                  <g fill="none" stroke="var(--diagram-stroke)" strokeWidth="1.5">
                    <path d="M116 95 H186" />
                    <path d="M294 95 C332 95 332 34 380 34" />
                    <path d="M294 95 H380" />
                    <path d="M294 95 C332 95 332 156 380 156" />
                  </g>
                  <g fill="none" stroke="var(--primary)" strokeWidth="2.4" strokeLinecap="round">
                    <path className="dg-pulse" d="M116 95 H186" />
                    <path className="dg-pulse" style={{ animationDelay: "0.35s" }} d="M294 95 C332 95 332 34 380 34" />
                    <path className="dg-pulse" style={{ animationDelay: "0.7s" }} d="M294 95 H380" />
                    <path
                      className="dg-pulse"
                      style={{ animationDelay: "1.05s" }}
                      d="M294 95 C332 95 332 156 380 156"
                    />
                  </g>
                  <g transform="translate(8 65)">
                    <rect
                      width="108"
                      height="60"
                      rx="5"
                      fill="var(--diagram-node-bg)"
                      stroke="var(--diagram-node-stroke)"
                    />
                    <text
                      x="14"
                      y="25"
                      fill="var(--muted-foreground)"
                      fontFamily="IBM Plex Mono, monospace"
                      fontSize="10.5"
                    >
                      INPUT
                    </text>
                    <text
                      x="14"
                      y="45"
                      fill="var(--foreground)"
                      fontFamily="IBM Plex Sans, sans-serif"
                      fontSize="14"
                      fontWeight="500"
                    >
                      WidgetNode
                    </text>
                  </g>
                  <g transform="translate(186 59)">
                    <rect
                      width="108"
                      height="72"
                      rx="5"
                      fill="var(--diagram-node-bg)"
                      stroke="var(--primary)"
                      strokeWidth="1.5"
                    />
                    <text x="14" y="28" fill="var(--primary)" fontFamily="IBM Plex Mono, monospace" fontSize="10.5">
                      ENGINE
                    </text>
                    <text
                      x="14"
                      y="50"
                      fill="var(--foreground)"
                      fontFamily="IBM Plex Sans, sans-serif"
                      fontSize="14"
                      fontWeight="500"
                    >
                      SceneBuilder
                    </text>
                  </g>
                  <g transform="translate(380 10)">
                    <rect
                      width="172"
                      height="48"
                      rx="5"
                      fill="var(--diagram-node-bg)"
                      stroke="var(--diagram-node-stroke)"
                    />
                    <text
                      x="14"
                      y="21"
                      fill="var(--muted-foreground)"
                      fontFamily="IBM Plex Mono, monospace"
                      fontSize="10"
                    >
                      GPU · WGPU + WGSL
                    </text>
                    <text
                      x="14"
                      y="38"
                      fill="var(--foreground)"
                      fontFamily="IBM Plex Sans, sans-serif"
                      fontSize="13"
                      fontWeight="500"
                    >
                      cosmic-text surface
                    </text>
                  </g>
                  <g transform="translate(380 71)">
                    <rect
                      width="172"
                      height="48"
                      rx="5"
                      fill="var(--diagram-node-bg)"
                      stroke="var(--diagram-node-stroke)"
                    />
                    <text
                      x="14"
                      y="21"
                      fill="var(--muted-foreground)"
                      fontFamily="IBM Plex Mono, monospace"
                      fontSize="10"
                    >
                      PLATFORM HOST
                    </text>
                    <text
                      x="14"
                      y="38"
                      fill="var(--foreground)"
                      fontFamily="IBM Plex Sans, sans-serif"
                      fontSize="13"
                      fontWeight="500"
                    >
                      Native View Island
                    </text>
                  </g>
                  <g transform="translate(380 132)">
                    <rect
                      width="172"
                      height="48"
                      rx="5"
                      fill="var(--diagram-node-bg)"
                      stroke="var(--diagram-node-stroke)"
                    />
                    <text
                      x="14"
                      y="21"
                      fill="var(--muted-foreground)"
                      fontFamily="IBM Plex Mono, monospace"
                      fontSize="10"
                    >
                      TERMINAL · TUI
                    </text>
                    <text
                      x="14"
                      y="38"
                      fill="var(--foreground)"
                      fontFamily="IBM Plex Sans, sans-serif"
                      fontSize="13"
                      fontWeight="500"
                    >
                      crossterm CellBuffer
                    </text>
                  </g>
                </svg>
              </div>
              <div className="grid grid-cols-1 gap-2 border-bs border-border pbs-4">
                {shaderPipeline.map((item) => (
                  <div key={item.stage} className="flex items-center justify-between gap-2 font-mono text-xs">
                    <span className="text-foreground">
                      <span className="text-primary">{item.stage}</span> · {item.spec}
                    </span>
                    <Badge variant="secondary">{item.badge}</Badge>
                  </div>
                ))}
              </div>
            </CardContent>
          </Card>

          <Card className="bk-card flex flex-col justify-between gap-0 rounded-lg border border-border bg-stage/95 py-0 ring-0 transition-colors hover:border-input">
            <CardHeader className="px-7 pbs-7 pbe-5">
              <CardTitle className="text-[20px] font-medium">{t("backends.card2Title")}</CardTitle>
              <CardDescription className="text-base text-muted-foreground">{t("backends.card2Desc")}</CardDescription>
            </CardHeader>
            <CardContent className="mbs-auto border-bs border-border bg-code-bg p-0">
              <div className="flex items-center justify-between border-be border-border bg-surface/65 px-5 py-2.5 font-mono text-xs text-muted-foreground">
                <span className="flex items-center gap-2 text-foreground">
                  <img src="/icons/file-rust.svg" alt="" className="size-4" width={16} height={16} loading="lazy" />
                  examples/hello-world.rs
                </span>
                <Badge variant="secondary">Rust 1.85</Badge>
              </div>
              <pre className="m-0 overflow-x-auto px-5 py-4 font-mono text-[13px] leading-relaxed text-foreground">
                <code>{HELLO_WORLD_FULL}</code>
              </pre>
            </CardContent>
          </Card>

          <Card className="bk-card flex flex-col justify-between gap-0 rounded-lg border border-border bg-stage/95 py-0 ring-0 transition-colors hover:border-input">
            <CardHeader className="px-7 pbs-7 pbe-5">
              <CardTitle className="text-[20px] font-medium">{t("backends.card3Title")}</CardTitle>
              <CardDescription className="text-base text-muted-foreground">{t("backends.card3Desc")}</CardDescription>
            </CardHeader>
            <CardContent className="mbs-auto border-bs border-border bg-code-bg p-0">
              <div className="flex items-center justify-between border-be border-border bg-surface/65 px-5 py-2.5 font-mono text-xs text-muted-foreground">
                <span className="text-foreground">{t("backends.hostCapabilities")}</span>
                <span>
                  {t("backends.capabilitiesEnabled", { active: activeCount, total: capabilityToggles.length })}
                </span>
              </div>
              <ul className="m-0 flex list-none flex-col divide-y divide-border px-5 py-2">
                {capabilityToggles.map((cap) => {
                  const checked = Boolean(switches[cap.id])
                  return (
                    <li key={cap.id} className="flex items-center justify-between gap-3 py-3">
                      <div className="flex min-w-0 flex-col">
                        <span className="truncate text-sm font-medium text-foreground">{cap.label}</span>
                        <span className="truncate text-xs text-muted-foreground">{cap.detail}</span>
                      </div>
                      <Switch
                        checked={checked}
                        onCheckedChange={(val) => setSwitches((prev) => ({ ...prev, [cap.id]: val }))}
                        aria-label={cap.label}
                      />
                    </li>
                  )
                })}
              </ul>
            </CardContent>
          </Card>

          <Card className="bk-card flex flex-col justify-between gap-0 rounded-lg border border-border bg-stage/95 py-0 ring-0 transition-colors hover:border-input">
            <CardHeader className="px-7 pbs-7 pbe-5">
              <CardTitle className="text-[20px] font-medium">{t("backends.card4Title")}</CardTitle>
              <CardDescription className="text-base text-muted-foreground">{t("backends.card4Desc")}</CardDescription>
            </CardHeader>
            <CardContent className="mbs-auto border-bs border-border bg-code-bg p-0">
              <div className="flex items-center justify-between border-be border-border bg-surface/65 px-5 py-2.5 font-mono text-xs text-muted-foreground">
                <span className="text-foreground">cargo publish --workspace --dry-run</span>
                <Badge variant="accent">{t("backends.gatesBadge")}</Badge>
              </div>
              <ol className="m-0 flex list-none flex-col divide-y divide-border px-5 py-2">
                {releaseGates.map((gate) => (
                  <li key={gate.cmd} className="flex items-center justify-between gap-3 py-2.5 font-mono text-xs">
                    <span className="flex min-w-0 items-center gap-2.5">
                      <span className="grid size-5 shrink-0 place-items-center rounded-xs border border-border/50 bg-icon-plate p-0.5">
                        <img
                          src={gate.icon}
                          alt=""
                          className="size-3.5 object-contain"
                          width={14}
                          height={14}
                          loading="lazy"
                        />
                      </span>
                      <span className="font-medium text-foreground">{gate.step}</span>
                      <span className="hidden truncate text-muted-foreground sm:inline">{gate.cmd}</span>
                    </span>
                    <span className="inline-flex shrink-0 items-center gap-1 text-foreground">
                      <CheckIcon size={12} weight="bold" className="text-primary" aria-hidden="true" />
                      {gate.status}
                    </span>
                  </li>
                ))}
              </ol>
            </CardContent>
          </Card>
        </div>
      </div>
    </section>
  )
}

import { useGSAP } from "@gsap/react"
import { ArrowRightIcon } from "@phosphor-icons/react"
import { Link } from "@tanstack/react-router"
import { cn } from "cn"
import { gsap } from "gsap"
import { ScrollTrigger } from "gsap/ScrollTrigger"
import { useRef, useState } from "react"
import { useTranslation } from "react-i18next"

import { Badge } from "@/components/ui/badge"

import { sceneState } from "./scene-state"

gsap.registerPlugin(useGSAP, ScrollTrigger)

export function ArchitectureChaptersSection() {
  const { t } = useTranslation()
  const sectionRef = useRef<HTMLElement>(null)
  const progressBarRef = useRef<HTMLDivElement>(null)
  const [activeLayer, setActiveLayer] = useState(0)

  const archLayers = t("architecture.layers", { returnObjects: true })

  useGSAP(
    () => {
      const mm = gsap.matchMedia()

      mm.add(
        {
          isDesktop: "(min-width: 1024px)",
          reduceMotion: "(prefers-reduced-motion: reduce)",
        },
        (ctx) => {
          const isDesktop = Boolean(ctx.conditions?.isDesktop)
          const reduceMotion = Boolean(ctx.conditions?.reduceMotion)

          if (reduceMotion) return

          // Pinned 3D Exploded Monolith choreography on desktop
          if (isDesktop && sectionRef.current) {
            const tl = gsap.timeline({
              scrollTrigger: {
                trigger: sectionRef.current,
                start: "top top",
                end: "+=260%",
                pin: true,
                scrub: 1,
                anticipatePin: 1,
                onUpdate(self) {
                  const p = self.progress
                  const idx = Math.min(4, Math.floor(p * 5))
                  setActiveLayer(idx)
                  sceneState.focusLayer = idx
                  if (progressBarRef.current) {
                    progressBarRef.current.style.transform = `scaleY(${Math.max(0.06, p)})`
                  }
                },
                onLeave() {
                  sceneState.focusLayer = -1
                },
                onLeaveBack() {
                  sceneState.focusLayer = -1
                },
              },
            })

            // Stage A: Shift monolith right & explode 5 layers apart while orbiting camera
            tl.to(
              sceneState,
              {
                offsetX: 0.38,
                offsetY: 0.0,
                explode: 1.0,
                camYaw: 1.65,
                camPitch: 0.16,
                camDist: 4.55,
                ringSpin: 2.6,
                dim: 0.08,
                duration: 0.55,
                ease: "none",
              },
              0,
            )
              // Stage B: Morph into luminous Terminal-Cell coordinate scan on Layer 4 & 5
              .to(
                sceneState,
                {
                  cellMorph: 0.9,
                  camYaw: 2.85,
                  camPitch: 0.28,
                  camDist: 4.2,
                  ringSpin: 4.4,
                  duration: 0.45,
                  ease: "none",
                },
                0.55,
              )
          } else {
            // Mobile / tablet smooth entrance
            gsap.from(".arch-step-card", {
              y: 28,
              autoAlpha: 0,
              duration: 0.65,
              stagger: 0.08,
              ease: "power3.out",
              scrollTrigger: {
                trigger: sectionRef.current,
                start: "top 80%",
                once: true,
              },
            })
          }
        },
      )

      return () => mm.revert()
    },
    { scope: sectionRef },
  )

  function selectLayerManually(idx: number) {
    setActiveLayer(idx)
    gsap.to(sceneState, {
      focusLayer: idx,
      explode: 0.92,
      camYaw: 0.8 + idx * 0.45,
      cellMorph: idx >= 3 ? 0.78 : 0.05,
      duration: 0.7,
      ease: "power3.out",
      overwrite: "auto",
    })
  }

  return (
    <section
      ref={sectionRef}
      className="relative z-10 flex min-h-svh items-center py-24 lg:h-svh lg:py-0"
      id="architecture"
      aria-labelledby="arch-h"
    >
      <div className="wrap grid grid-cols-12 items-center gap-6">
        {/* Left synchronized specification stack */}
        <div className="col-span-12 flex flex-col gap-6 lg:col-span-6">
          <div className="flex flex-col gap-3">
            <span className="font-mono text-[13px] text-primary">{t("architecture.eyebrow")}</span>
            <h2
              id="arch-h"
              className="text-[clamp(30px,2.2vw+20px,52px)] leading-[1.08] font-medium tracking-[-0.03em]"
            >
              {t("architecture.title")}
            </h2>
            <p className="max-w-[48ch] text-base leading-relaxed text-foreground/85">{t("architecture.subtitle")}</p>
          </div>

          <div className="relative flex gap-4">
            {/* Vertical scrub progress rail */}
            <div className="relative hidden w-0.5 shrink-0 overflow-clip bg-border lg:block" aria-hidden="true">
              <div
                ref={progressBarRef}
                className="h-full w-full origin-top bg-primary transition-transform duration-75"
                style={{ transform: "scaleY(0.15)" }}
              />
            </div>

            <ol className="m-0 flex flex-1 list-none flex-col gap-2.5 p-0">
              {archLayers.map((layer, idx) => {
                const isOn = activeLayer === idx
                return (
                  <li key={layer.code} className="arch-step-card">
                    <button
                      type="button"
                      onClick={() => selectLayerManually(idx)}
                      aria-pressed={isOn}
                      className={cn(
                        "flex w-full cursor-pointer flex-col gap-1.5 rounded-md border px-4 py-3.5 text-start backdrop-blur-md transition-[border-color,background-color,transform] duration-200 active:scale-[0.99]",
                        isOn
                          ? "border-primary/70 bg-stage/92 shadow-lg"
                          : "border-border/70 bg-stage/60 hover:border-input hover:bg-stage/80",
                      )}
                    >
                      <div className="flex items-center justify-between gap-2">
                        <span
                          className={cn(
                            "font-mono text-xs font-medium",
                            isOn ? "text-primary" : "text-muted-foreground",
                          )}
                        >
                          {layer.code} · {layer.crateName}
                        </span>
                        <Badge variant={isOn ? "accent" : "secondary"}>{layer.tag}</Badge>
                      </div>
                      <h3 className="text-[17px] leading-snug font-medium text-foreground">{layer.title}</h3>
                      {isOn ? <p className="text-sm leading-relaxed text-foreground/85">{layer.body}</p> : null}
                    </button>
                  </li>
                )
              })}
            </ol>
          </div>

          <Link className="iron-link w-fit" to="/docs/$slug" params={{ slug: "architecture" }}>
            <span>{t("architecture.cta")}</span>
            <ArrowRightIcon className="iron-arrow size-4" aria-hidden="true" />
          </Link>
        </div>

        {/* Right half stays open so the real-time exploding 3D WebGL titanium monolith shines unobstructed */}
        <div className="col-span-12 hidden flex-col items-end justify-end self-end pbe-4 lg:col-span-6 lg:flex">
          <div className="rounded-md border border-border/80 bg-stage/78 px-4 py-3 font-mono text-xs text-foreground/85 backdrop-blur-md">
            <span className="text-primary">
              {t("architecture.activeLayerPrefix", { current: activeLayer + 1, total: archLayers.length })}
            </span>
            <span className="mx-2 text-muted-foreground">·</span>
            <span>{archLayers[activeLayer]?.crateName}</span>
          </div>
        </div>
      </div>
    </section>
  )
}

import { useGSAP } from "@gsap/react"
import { ArrowRightIcon } from "@phosphor-icons/react"
import { Link } from "@tanstack/react-router"
import { cn } from "cn"
import { gsap } from "gsap"
import { ScrollTrigger } from "gsap/ScrollTrigger"
import { useRef, useState } from "react"
import { useTranslation } from "react-i18next"

import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"

import { sceneState } from "./scene-state"

gsap.registerPlugin(useGSAP, ScrollTrigger)

const ECOSYSTEM_MARKS = [
  { name: "Rust", icon: "/icons/rust.svg" },
  { name: "Cargo", icon: "/icons/cargo.svg" },
  { name: "Vulkan", icon: "/icons/vulkan.svg" },
  { name: "Apple", icon: "/icons/apple.svg" },
  { name: "Linux", icon: "/icons/linux-tux.svg" },
  { name: "Windows", icon: "/icons/windows.svg" },
  { name: "Android", icon: "/icons/android.svg" },
  { name: "GitHub", icon: "/icons/github.svg" },
]

export function WorkspaceCratesSection() {
  const { t } = useTranslation()
  const sectionRef = useRef<HTMLElement>(null)
  const [layerFilter, setLayerFilter] = useState(0)

  const layerFilters = t("crates.layerFilters", { returnObjects: true })
  const crates = t("crates.items", { returnObjects: true })
  const proofCounts = t("crates.proofCounts", { returnObjects: true })

  useGSAP(
    () => {
      const mm = gsap.matchMedia()
      mm.add("(prefers-reduced-motion: no-preference)", () => {
        gsap.set(".crate-card", { y: 36, autoAlpha: 0 })
        ScrollTrigger.batch(".crate-card", {
          start: "top 86%",
          once: true,
          onEnter: (batch) => {
            gsap.to(batch, {
              y: 0,
              autoAlpha: 1,
              duration: 0.72,
              stagger: 0.06,
              ease: "power3.out",
              overwrite: true,
            })
          },
        })

        // Smooth GSAP counter roll-up on scroll enter
        const countNodes = sectionRef.current?.querySelectorAll<HTMLElement>("[data-count-target]")
        if (countNodes?.length) {
          ScrollTrigger.create({
            trigger: ".crate-proof-row",
            start: "top 88%",
            once: true,
            onEnter: () => {
              countNodes.forEach((node) => {
                const target = Number(node.dataset.countTarget || 0)
                if (target === 0) return
                const proxy = { n: 0 }
                gsap.to(proxy, {
                  n: target,
                  duration: 0.9,
                  ease: "power2.out",
                  onUpdate: () => {
                    node.textContent = String(Math.round(proxy.n))
                  },
                })
              })
            },
          })
        }
      })
      return () => mm.revert()
    },
    { scope: sectionRef },
  )

  function pickLayer(id: number) {
    setLayerFilter(id)
    gsap.to(sceneState, {
      focusLayer: id === 0 ? -1 : id - 1,
      camYaw: id === 0 ? 1.8 : 0.65 + id * 0.42,
      explode: id === 0 ? 0.3 : 0.75,
      duration: 0.75,
      ease: "power3.out",
      overwrite: "auto",
    })
  }

  return (
    <section
      ref={sectionRef}
      className="relative z-10 border-bs border-border/70 bg-stage/82 py-24 backdrop-blur-md lg:py-32"
      id="crates"
      aria-labelledby="crates-h"
    >
      <div className="wrap flex flex-col gap-10">
        <div className="flex flex-col items-start justify-between gap-4 lg:flex-row lg:items-end">
          <div className="flex flex-col gap-3">
            <span className="font-mono text-[13px] text-primary">{t("crates.eyebrow")}</span>
            <h2
              id="crates-h"
              className="text-[clamp(30px,2.2vw+20px,50px)] leading-[1.08] font-medium tracking-[-0.03em]"
            >
              {t("crates.title")}
            </h2>
            <p className="max-w-[54ch] text-base leading-relaxed text-muted-foreground">{t("crates.subtitle")}</p>
          </div>
          <Link className="iron-link" to="/docs/$slug" params={{ slug: "architecture" }}>
            <span>{t("crates.cta")}</span>
            <ArrowRightIcon className="iron-arrow size-4" aria-hidden="true" />
          </Link>
        </div>

        {/* Interactive Layer Filter */}
        <div className="flex flex-wrap items-center gap-2">
          {layerFilters.map((item) => (
            <Button
              key={item.id}
              type="button"
              size="sm"
              variant={layerFilter === item.id ? "default" : "outline"}
              onClick={() => pickLayer(item.id)}
            >
              {item.label}
            </Button>
          ))}
        </div>

        {/* 11-Crate Bento Grid */}
        <div className="grid grid-cols-1 gap-4 md:grid-cols-2 lg:grid-cols-3">
          {crates.map((crate) => {
            const dimmed = layerFilter !== 0 && crate.layer !== layerFilter
            const highlighted = layerFilter !== 0 && crate.layer === layerFilter
            return (
              <div
                key={crate.name}
                className={cn(
                  "crate-card flex flex-col justify-between gap-4 rounded-lg border bg-card/90 p-6 transition-[opacity,border-color,transform] duration-200",
                  highlighted
                    ? "border-primary/70 shadow-lg"
                    : "border-border hover:-translate-y-0.5 hover:border-input",
                  dimmed && "opacity-35",
                )}
              >
                <div className="flex flex-col gap-3">
                  <div className="flex items-center justify-between gap-2">
                    <span className="font-mono text-xs text-primary">{crate.layerLabel}</span>
                    <Badge variant={crate.published ? "accent" : "secondary"}>
                      {crate.published ? t("crates.badgePublished") : t("crates.badgeWorkspace")}
                    </Badge>
                  </div>
                  <h3 className="font-mono text-lg font-medium text-foreground">{crate.name}</h3>
                  <p className="text-sm leading-relaxed text-foreground/85">{crate.summary}</p>
                </div>
                <p className="border-bs border-border/70 pbs-3 font-mono text-xs text-muted-foreground">
                  {t("crates.depsPrefix")} {crate.deps}
                </p>
              </div>
            )
          })}
        </div>

        {/* Proof stats + Ecosystem Icons */}
        <div className="crate-proof-row grid grid-cols-12 items-center gap-8 border-bs border-border pbs-10">
          <div className="col-span-12 grid grid-cols-2 gap-6 sm:grid-cols-4 lg:col-span-7">
            {proofCounts.map((item) => (
              <div key={item.label} className="flex flex-col gap-1">
                <p
                  className="text-[clamp(30px,1.4vw+24px,44px)] leading-none font-medium tracking-tight text-foreground tabular-nums"
                  data-count-target={item.value}
                >
                  {item.value}
                </p>
                <p className="text-sm text-muted-foreground">{item.label}</p>
              </div>
            ))}
          </div>

          <div className="col-span-12 flex flex-wrap items-center gap-2.5 lg:col-span-5 lg:justify-end">
            {ECOSYSTEM_MARKS.map((tool) => (
              <span
                key={tool.name}
                title={tool.name}
                className="flex size-10 items-center justify-center rounded-sm border border-border/50 bg-icon-plate p-2"
              >
                <img
                  src={tool.icon}
                  alt={tool.name}
                  className="max-h-full max-w-full object-contain"
                  width={24}
                  height={24}
                  loading="lazy"
                />
              </span>
            ))}
          </div>
        </div>
      </div>
    </section>
  )
}

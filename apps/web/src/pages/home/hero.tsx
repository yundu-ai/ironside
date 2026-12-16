import { useGSAP } from "@gsap/react"
import { ArrowDownIcon, ArrowRightIcon } from "@phosphor-icons/react"
import { Link } from "@tanstack/react-router"
import { gsap } from "gsap"
import { ScrollTrigger } from "gsap/ScrollTrigger"
import { useRef } from "react"
import { useTranslation } from "react-i18next"

import { Magnetic } from "@/components/site/magnetic"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"

import { resetSceneState, sceneState } from "./scene-state"

gsap.registerPlugin(useGSAP, ScrollTrigger)

export function Hero() {
  const { t } = useTranslation()
  const heroRef = useRef<HTMLElement>(null)

  useGSAP(
    () => {
      document.documentElement.classList.add("m-enter-done")
      const mm = gsap.matchMedia()

      mm.add(
        {
          reduceMotion: "(prefers-reduced-motion: reduce)",
          isDesktop: "(min-width: 1024px)",
        },
        (ctx) => {
          const reduceMotion = Boolean(ctx.conditions?.reduceMotion)
          const isDesktop = Boolean(ctx.conditions?.isDesktop)
          if (reduceMotion) {
            resetSceneState()
            return
          }

          // Master entrance timeline: 3D camera swoops in while masked headline lines rise
          sceneState.camDist = 5.6
          sceneState.explode = 0.42
          sceneState.camYaw = 0.15
          sceneState.offsetX = isDesktop ? 0.24 : 0.0
          sceneState.dim = 0.0
          sceneState.cellMorph = 0.0
          sceneState.focusLayer = -1.0

          const introTl = gsap.timeline({ defaults: { ease: "power4.out" } })
          introTl
            .to(
              sceneState,
              {
                camDist: 3.75,
                explode: 0.08,
                camYaw: 0.52,
                offsetX: isDesktop ? 0.24 : 0.0,
                duration: 1.5,
                ease: "power3.out",
              },
              0,
            )
            .from(
              ".hero-line",
              {
                yPercent: 115,
                duration: 1.05,
                stagger: 0.1,
              },
              0.1,
            )
            .from(
              ".hero-fade",
              {
                y: 22,
                autoAlpha: 0,
                duration: 0.78,
                stagger: 0.08,
                ease: "power3.out",
              },
              0.42,
            )

          // Continuous scroll exit from Hero into Marquee + Pinned 3D Architecture
          gsap.to(sceneState, {
            camPitch: 0.42,
            ringSpin: 1.1,
            ease: "none",
            scrollTrigger: {
              trigger: heroRef.current,
              start: "top top",
              end: "bottom top",
              scrub: 1,
            },
          })

          // Subtle floating scroll-cue indicator
          gsap.to(".hero-scroll-dot", {
            y: 6,
            duration: 1.1,
            repeat: -1,
            yoyo: true,
            ease: "sine.inOut",
          })
        },
      )

      return () => mm.revert()
    },
    { scope: heroRef },
  )

  return (
    <section
      ref={heroRef}
      className="relative z-10 flex min-h-svh flex-col justify-between pbs-[calc(var(--nav-h)+28px)] pbe-8 sm:pbs-[calc(var(--nav-h)+40px)] sm:pbe-10"
      data-enter=""
      aria-labelledby="hero-h"
    >
      {/* Top industrial telemetry bar */}
      <div className="wrap flex items-center justify-between gap-4 font-mono text-[13px] text-foreground/80">
        <span className="hero-fade flex items-center gap-3">
          <span className="text-primary">+</span>
          <span>{t("hero.versionTag")}</span>
        </span>
        <div className="hero-fade hidden items-center gap-2 sm:flex">
          <Badge variant="accent">[GPU: WGPU]</Badge>
          <Badge variant="outline">[TERM: CELL]</Badge>
          <Badge variant="outline">[ISLAND: NATIVE]</Badge>
        </div>
        <span className="hero-fade hidden font-mono text-muted-foreground lg:inline">{t("hero.rustTag")}</span>
      </div>

      {/* Center-left kinetic headline framed over the live 3D titanium monolith */}
      <div className="wrap my-auto py-12 sm:py-16">
        <div className="hero-text grid grid-cols-12 items-end gap-6">
          <div className="col-span-12 flex flex-col gap-6 lg:col-span-8">
            <h1
              id="hero-h"
              className="text-[clamp(42px,5.2vw+18px,92px)] leading-[1.04] font-medium tracking-[-0.04em] text-foreground"
            >
              <span className="block overflow-clip pbe-1">
                <span className="hero-line block">{t("hero.headlineLine1")}</span>
              </span>
              <span className="block overflow-clip pbe-1">
                <span className="hero-line block text-foreground/88">{t("hero.headlineLine2")}</span>
              </span>
            </h1>

            <p className="hero-fade max-w-[44ch] text-[clamp(17px,0.35vw+15.5px,21px)] leading-relaxed text-foreground/90">
              {t("hero.subtitle")}
            </p>

            <div className="hero-fade flex flex-wrap items-center gap-4 pbs-2">
              <Magnetic>
                <Button render={<Link to="/docs" />} nativeButton={false}>
                  <span>{t("hero.ctaPrimary")}</span>
                  <ArrowRightIcon data-icon="inline-end" aria-hidden="true" />
                </Button>
              </Magnetic>
              <Magnetic strength={0.18}>
                <Button
                  variant="outline"
                  className="bg-background/65 backdrop-blur-sm"
                  render={<a href="#architecture" />}
                  nativeButton={false}
                >
                  {t("hero.ctaSecondary")}
                </Button>
              </Magnetic>
            </div>
          </div>

          <div className="hero-fade col-span-12 hidden flex-col items-end gap-3 text-end font-mono text-[13px] text-foreground/75 lg:col-span-4 lg:flex">
            <div className="rounded-md border border-border bg-stage/75 px-4 py-3 backdrop-blur-md">
              <p className="text-primary">{t("hero.zeroRuntimeTitle")}</p>
              <p className="mbs-1 text-foreground">{t("hero.zeroRuntimeBody")}</p>
            </div>
          </div>
        </div>
      </div>

      {/* Bottom crosshair scroll strip */}
      <div className="wrap hero-fade flex items-center justify-between gap-4 border-bs border-border/70 pbs-4 font-mono text-[13px] text-muted-foreground">
        <span>+</span>
        <a
          href="#architecture"
          className="inline-flex items-center gap-2 text-foreground/85 no-underline transition-colors hover:text-primary"
        >
          <span>{t("hero.scrollCue")}</span>
          <ArrowDownIcon className="hero-scroll-dot size-3.5 text-primary" aria-hidden="true" />
        </a>
        <span>+</span>
      </div>
    </section>
  )
}

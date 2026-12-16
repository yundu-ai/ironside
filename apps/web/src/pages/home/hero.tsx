import { useGSAP } from "@gsap/react"
import { gsap } from "gsap"
import { ScrollTrigger } from "gsap/ScrollTrigger"
import { useEffect, useRef, useState } from "react"
import { useTranslation } from "react-i18next"

import { RollButton } from "@/components/site/roll-button"
import { BorderBeam } from "@/components/ui/border-beam"
import { mountMeshScene } from "@/lib/mesh-renderer"
import { buildHeroSculptureMesh } from "@/lib/mesh3d"

gsap.registerPlugin(useGSAP, ScrollTrigger)

export function Hero() {
  const { t } = useTranslation("home")
  const sectionRef = useRef<HTMLElement>(null)
  const canvasRef = useRef<HTMLCanvasElement>(null)
  const [ready, setReady] = useState(false)

  const rigRef = useRef({ camDist: 4.9, spin: 0, ptrX: 0, ptrY: 0 })

  useEffect(() => {
    const canvas = canvasRef.current
    if (!canvas) return
    const reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)").matches

    const ptrXTo = gsap.quickTo(rigRef.current, "ptrX", { duration: 0.55, ease: "power3.out" })
    const ptrYTo = gsap.quickTo(rigRef.current, "ptrY", { duration: 0.55, ease: "power3.out" })

    function onPointerMove(e: PointerEvent) {
      if (e.pointerType !== "mouse") return
      ptrXTo((e.clientX / Math.max(window.innerWidth, 1) - 0.5) * 2)
      ptrYTo((e.clientY / Math.max(window.innerHeight, 1) - 0.5) * 2)
    }

    if (!reducedMotion) {
      window.addEventListener("pointermove", onPointerMove, { passive: true })
    }

    const geometry = buildHeroSculptureMesh()
    const unmount = mountMeshScene({
      canvas,
      geometry,
      theme: 0,
      clearColor: [0.024, 0.027, 0.036],
      withStars: true,
      staticFrame: reducedMotion,
      onReady: () => setReady(true),
      getTransform: (elapsed) => ({
        rotX: 0.24 + Math.sin(elapsed * 0.45) * 0.14 + rigRef.current.ptrY * 0.35,
        rotY: elapsed * 0.34 + rigRef.current.spin * 1.4 + rigRef.current.ptrX * 0.45,
        rotZ: Math.cos(elapsed * 0.3) * 0.08,
        posX: 0,
        posY: Math.sin(elapsed * 0.8) * 0.06,
        posZ: 0,
        camDist: rigRef.current.camDist,
        scroll: rigRef.current.spin * 0.4,
      }),
    })

    return () => {
      window.removeEventListener("pointermove", onPointerMove)
      unmount()
    }
  }, [])

  useGSAP(
    () => {
      const mm = gsap.matchMedia()
      mm.add("(prefers-reduced-motion: no-preference)", () => {
        const tl = gsap.timeline({ defaults: { ease: "power4.out" } })
        tl.from(".hero-line", { yPercent: 110, duration: 0.95, stagger: 0.08 }, 0.05).from(
          ".hero-fade",
          { y: 16, autoAlpha: 0, duration: 0.72, stagger: 0.07, ease: "power3.out" },
          0.25,
        )

        gsap.to(rigRef.current, {
          camDist: 3.7,
          spin: 1.5,
          ease: "none",
          scrollTrigger: {
            trigger: sectionRef.current,
            start: "top top",
            end: "bottom top",
            scrub: 0.35,
          },
        })
      })
      return () => mm.revert()
    },
    { scope: sectionRef },
  )

  return (
    <section
      ref={sectionRef}
      className="relative flex min-h-svh flex-col justify-between bg-background pt-[calc(var(--nav-h)+28px)] pb-7 sm:pt-[calc(var(--nav-h)+36px)]"
      aria-labelledby="hero-h"
    >
      <div className="wrap grid grid-cols-12 items-end gap-6 pb-6 sm:pb-8">
        <div className="col-span-12 lg:col-span-7">
          <h1
            id="hero-h"
            className="text-[clamp(36px,3.8vw+16px,66px)] leading-[1.02] font-normal tracking-[-0.04em] text-foreground"
          >
            <span className="block overflow-hidden pb-0.5">
              <span className="hero-line block">{t("hero.headlineLine1")}</span>
            </span>
            <span className="block overflow-hidden pb-0.5">
              <span className="hero-line block text-foreground/75">{t("hero.headlineLine2")}</span>
            </span>
          </h1>
        </div>

        <div className="hero-fade col-span-12 flex flex-col items-start gap-4 lg:col-span-5 lg:items-end lg:text-right">
          <p className="max-w-[38ch] text-[17px] leading-relaxed text-muted-foreground">{t("hero.subtitle")}</p>
          <div className="flex flex-wrap items-center gap-3">
            <RollButton label={t("hero.ctaPrimary")} to="/docs" variant="primary" />
            <RollButton label={t("hero.ctaSecondary")} href="#spacefarer" variant="outline" />
          </div>
        </div>
      </div>

      <div className="wrap flex flex-1 flex-col">
        <div
          data-cursor="3D"
          className="relative min-h-[380px] flex-1 overflow-hidden rounded-2xl border border-border/80 bg-[#060709] sm:min-h-[460px]"
        >
          <div
            aria-hidden="true"
            className="pointer-events-none absolute inset-0 bg-[radial-gradient(52%_58%_at_50%_50%,rgba(148,169,198,0.14)_0%,rgba(255,74,31,0.08)_38%,rgba(6,7,9,0)_74%)]"
          />
          <canvas
            ref={canvasRef}
            className={
              ready
                ? "gl-canvas is-ready absolute inset-0 block size-full"
                : "gl-canvas absolute inset-0 block size-full"
            }
            aria-hidden="true"
          />
          <div
            className="pointer-events-none absolute inset-x-0 top-0 flex items-center justify-between px-5 py-4 font-mono text-xs tracking-wider text-foreground/75"
            aria-hidden="true"
          >
            <span>{t("hero.versionTag")}</span>
            <span className="hidden sm:inline">{t("hero.stageStack")}</span>
          </div>
          <BorderBeam size={160} duration={9} colorFrom="#ff4a1f" colorTo="#9fb4d1" />
        </div>

        <div className="hero-fade mt-5 flex items-center justify-between font-mono text-xs tracking-[0.18em] text-muted-foreground">
          <span>+</span>
          <span className="hidden sm:inline">+</span>
          <a href="#vision" className="text-foreground/80 no-underline transition-colors hover:text-primary">
            {t("hero.scrollCue")}
          </a>
          <span className="hidden sm:inline">+</span>
          <span>+</span>
        </div>
      </div>
    </section>
  )
}

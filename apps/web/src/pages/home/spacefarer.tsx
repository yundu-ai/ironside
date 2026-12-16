import { useGSAP } from "@gsap/react"
import { cn } from "cn"
import gsap from "gsap"
import { ScrollTrigger } from "gsap/ScrollTrigger"
import { useEffect, useRef, useState } from "react"

import { RollButton } from "@/components/site/roll-button"
import { mountMeshScene } from "@/lib/mesh-renderer"
import { buildAstronautMesh } from "@/lib/mesh3d"

gsap.registerPlugin(useGSAP, ScrollTrigger)

export function SpacefarerSection() {
  const trackRef = useRef<HTMLElement>(null)
  const canvasRef = useRef<HTMLCanvasElement>(null)
  const [ready, setReady] = useState(false)
  const [act, setAct] = useState<0 | 1 | 2>(0)

  const astroRef = useRef({
    progress: 0,
    rotY: -0.18,
    posX: 0,
    posY: 0.14,
    camDist: 4.8,
    ptrX: 0,
    ptrY: 0,
  })

  useEffect(() => {
    const canvas = canvasRef.current
    if (!canvas) return
    if (window.matchMedia("(prefers-reduced-motion: reduce)").matches) return

    const ptrXTo = gsap.quickTo(astroRef.current, "ptrX", { duration: 0.6, ease: "power3.out" })
    const ptrYTo = gsap.quickTo(astroRef.current, "ptrY", { duration: 0.6, ease: "power3.out" })

    function onMove(e: PointerEvent) {
      if (e.pointerType !== "mouse") return
      ptrXTo((e.clientX / Math.max(window.innerWidth, 1) - 0.5) * 2)
      ptrYTo((e.clientY / Math.max(window.innerHeight, 1) - 0.5) * 2)
    }

    window.addEventListener("pointermove", onMove, { passive: true })

    const geometry = buildAstronautMesh()
    const unmount = mountMeshScene({
      canvas,
      geometry,
      theme: 1,
      clearColor: [0.012, 0.015, 0.022],
      withStars: true,
      onReady: () => setReady(true),
      getTransform: (elapsed) => ({
        rotX: 0.1 + Math.cos(elapsed * 0.45) * 0.09 - astroRef.current.progress * 0.25 + astroRef.current.ptrY * 0.14,
        rotY: astroRef.current.rotY + Math.sin(elapsed * 0.35) * 0.14 + astroRef.current.ptrX * 0.18,
        rotZ: -0.12 + Math.sin(elapsed * 0.5) * 0.1 + astroRef.current.progress * 0.28,
        posX: astroRef.current.posX,
        posY: astroRef.current.posY + Math.sin(elapsed * 0.95) * 0.07,
        posZ: 0,
        camDist: astroRef.current.camDist,
        scroll: astroRef.current.progress,
      }),
    })

    return () => {
      window.removeEventListener("pointermove", onMove)
      unmount()
    }
  }, [])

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
          if (reduceMotion || !trackRef.current) return

          // Uses CSS position:sticky instead of ScrollTrigger pin:true to avoid DOM reparenting around the WebGL canvas.
          const tl = gsap.timeline({
            scrollTrigger: {
              trigger: trackRef.current,
              start: "top top",
              end: "bottom bottom",
              scrub: 0.35,
              onUpdate(self) {
                const p = self.progress
                astroRef.current.progress = p
                if (p < 0.35) setAct(0)
                else if (p < 0.7) setAct(1)
                else setAct(2)
              },
            },
          })

          tl.to(
            astroRef.current,
            {
              rotY: -0.58,
              posX: isDesktop ? 0.92 : 0,
              posY: 0.16,
              camDist: 3.9,
              duration: 0.5,
              ease: "none",
            },
            0,
          )
            .to(
              astroRef.current,
              {
                rotY: 0.56,
                posX: isDesktop ? -0.96 : 0,
                posY: isDesktop ? 0.18 : 0.34,
                camDist: 4.35,
                duration: 0.5,
                ease: "none",
              },
              0.5,
            )
            .to(".astro-bg-word", { xPercent: -12, ease: "none", duration: 1 }, 0)
        },
      )
      return () => mm.revert()
    },
    { scope: trackRef },
  )

  return (
    <section ref={trackRef} id="spacefarer" className="relative h-[260svh] bg-[#030407]" aria-labelledby="astro-h">
      <div className="sticky top-0 h-svh w-full overflow-hidden bg-[#030407]">
        <div
          className="pointer-events-none absolute inset-x-0 bottom-0 h-[36vh] bg-[radial-gradient(80%_90%_at_50%_118%,rgba(52,112,210,0.28)_0%,rgba(255,74,31,0.14)_36%,transparent_72%)]"
          aria-hidden="true"
        />

        <canvas
          ref={canvasRef}
          className={
            ready ? "gl-canvas is-ready absolute inset-0 block size-full" : "gl-canvas absolute inset-0 block size-full"
          }
          aria-hidden="true"
        />

        <div
          className="astro-bg-word pointer-events-none absolute inset-x-0 top-1/2 -translate-y-1/2 whitespace-nowrap font-display text-[clamp(88px,16vw,230px)] leading-none font-normal tracking-[-0.05em] text-foreground/[0.04] select-none"
          aria-hidden="true"
        >
          ZERO WEBVIEW · NATIVE RUST · IRONSIDE ENGINE ·
        </div>

        <div
          className={cn(
            "pointer-events-none absolute inset-0 flex flex-col justify-between py-24 transition-[opacity,transform] duration-500 sm:py-28",
            act === 0 ? "translate-y-0 opacity-100" : "-translate-y-6 opacity-0",
          )}
        >
          <div className="wrap flex items-center justify-between font-mono text-xs tracking-[0.16em] text-foreground/65">
            <span>+ ZERO-GRAVITY RUNTIME</span>
            <span>WGPU · SLANG · SPIR-V · CELLBUFFER</span>
          </div>

          <div className="wrap grid grid-cols-12 items-center gap-6">
            <div className="col-span-12 lg:col-span-5">
              <h2
                id="astro-h"
                className="text-[clamp(38px,4.4vw+14px,80px)] leading-[0.96] font-normal tracking-[-0.045em] text-foreground"
              >
                Step beyond the browser
              </h2>
            </div>
            <div className="col-span-12 lg:col-span-4 lg:col-start-9 lg:text-right">
              <p className="text-lg leading-relaxed text-foreground/82">
                No HTML parser. No CSS cascade. No hidden Chromium process eating gigabytes of RAM.
              </p>
            </div>
          </div>

          <div className="wrap flex items-center justify-between font-mono text-xs tracking-[0.18em] text-muted-foreground">
            <span>01 / 03</span>
            <span>KEEP SCROLLING</span>
          </div>
        </div>

        <div
          className={cn(
            "pointer-events-none absolute inset-0 flex items-center transition-[opacity,transform] duration-500",
            act === 1 ? "translate-y-0 opacity-100" : act < 1 ? "translate-y-8 opacity-0" : "-translate-y-8 opacity-0",
          )}
        >
          <div className="wrap grid grid-cols-12 items-center gap-6">
            <div className="col-span-12 flex flex-col gap-5 lg:col-span-5">
              <span className="font-mono text-xs tracking-[0.16em] text-primary">
                02 / 03 · SHADER &amp; RENDER PIPELINE
              </span>
              <h3 className="text-[clamp(34px,3.8vw+14px,66px)] leading-[0.98] font-normal tracking-[-0.04em] text-foreground">
                One RenderScene, every hardware target
              </h3>
              <p className="max-w-[40ch] text-base leading-relaxed text-foreground/82 sm:text-lg">
                Author WGSL or Slang shaders compiled through Naga and SPIR-V into cached Graphics, Compute and Ray
                Tracing pipelines alongside first-class crossterm terminal output.
              </p>
            </div>
          </div>
        </div>

        <div
          className={cn(
            "absolute inset-0 flex items-center transition-[opacity,transform] duration-500",
            act === 2 ? "pointer-events-auto translate-y-0 opacity-100" : "pointer-events-none translate-y-8 opacity-0",
          )}
        >
          <div className="wrap grid grid-cols-12 items-center gap-6">
            <div className="col-span-12 flex flex-col items-start gap-7 lg:col-span-6 lg:col-start-7">
              <span className="font-mono text-xs tracking-[0.16em] text-primary">03 / 03 · READY FOR CARGO</span>
              <h3 className="text-[clamp(38px,4.4vw+14px,76px)] leading-[0.96] font-normal tracking-[-0.045em] text-foreground">
                Ready to ship native Rust interfaces?
              </h3>
              <p className="max-w-[42ch] text-lg leading-relaxed text-foreground/82">
                Start with four runnable workspace examples covering wgpu desktop, macOS AppKit Native View Island and
                Terminal Cell rendering.
              </p>
              <div className="flex flex-wrap items-center gap-3">
                <RollButton label="Read the docs" to="/docs" variant="primary" />
                <RollButton label="Inspect 9 crates" href="#workspace" variant="outline" />
              </div>
            </div>
          </div>
        </div>
      </div>
    </section>
  )
}

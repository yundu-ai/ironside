import { useGSAP } from "@gsap/react"
import gsap from "gsap"
import { ScrollTrigger } from "gsap/ScrollTrigger"
import { useRef } from "react"

import { RollButton } from "@/components/site/roll-button"

gsap.registerPlugin(useGSAP, ScrollTrigger)

const FACTS = [
  { value: 10, suffix: "", label: "Flat Cargo crates" },
  { value: 5, suffix: "", label: "Strict dependency layers" },
  { value: 7, suffix: "", label: "Target platforms" },
  { value: 0, suffix: "", label: "WebViews or DOM nodes" },
]

export function Vision() {
  const sectionRef = useRef<HTMLElement>(null)

  useGSAP(
    () => {
      const mm = gsap.matchMedia()
      mm.add("(prefers-reduced-motion: no-preference)", () => {
        gsap.from(".vis-line", {
          yPercent: 112,
          duration: 1.05,
          stagger: 0.1,
          ease: "power4.out",
          scrollTrigger: {
            trigger: sectionRef.current,
            start: "top 75%",
            once: true,
          },
        })

        gsap.from(".vis-fade", {
          y: 28,
          autoAlpha: 0,
          duration: 0.85,
          stagger: 0.1,
          ease: "power3.out",
          scrollTrigger: {
            trigger: ".vis-body",
            start: "top 82%",
            once: true,
          },
        })

        const nodes = sectionRef.current?.querySelectorAll<HTMLElement>("[data-vis-count]")
        if (nodes?.length) {
          ScrollTrigger.create({
            trigger: ".vis-stats",
            start: "top 86%",
            once: true,
            onEnter: () => {
              nodes.forEach((node) => {
                const target = Number(node.dataset.visCount || 0)
                if (target === 0) return
                const proxy = { n: 0 }
                gsap.to(proxy, {
                  n: target,
                  duration: 1.0,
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

  return (
    <section
      ref={sectionRef}
      id="vision"
      className="relative bg-background py-28 sm:py-36 lg:py-44"
      aria-labelledby="vis-h"
    >
      <div className="wrap flex flex-col gap-16 lg:gap-24">
        <h2
          id="vis-h"
          className="text-[clamp(44px,6.4vw+12px,118px)] leading-[0.94] font-normal tracking-[-0.045em] text-foreground"
        >
          <span className="block overflow-hidden pb-1">
            <span className="vis-line block">Beyond WebView.</span>
          </span>
          <span className="block overflow-hidden pb-1">
            <span className="vis-line block text-foreground/45">Native in Rust.</span>
          </span>
        </h2>

        <div className="vis-body grid grid-cols-12 items-start gap-8">
          <div className="vis-fade col-span-12 lg:col-span-4">
            <p className="font-mono text-xs tracking-[0.16em] text-primary uppercase">// ARCHITECTURE PHILOSOPHY</p>
          </div>

          <div className="col-span-12 flex flex-col items-start gap-8 lg:col-span-7 lg:col-start-6">
            <p className="vis-fade text-[clamp(20px,1.35vw+14px,30px)] leading-[1.35] font-normal tracking-[-0.02em] text-foreground/92">
              Ironside decouples reactive Rust components and Taffy layout from concrete rendering backends. Every
              widget compiles to one RenderScene consumed natively by wgpu, platform Native View Islands and crossterm
              terminals.
            </p>
            <div className="vis-fade">
              <RollButton label="Read architecture spec" to="/docs" variant="outline" />
            </div>
          </div>
        </div>

        <div className="vis-stats grid grid-cols-2 gap-8 border-t border-border pt-10 lg:grid-cols-4">
          {FACTS.map((item) => (
            <div key={item.label} className="flex flex-col gap-1.5">
              <span
                className="text-[clamp(36px,2.4vw+20px,56px)] leading-none font-normal tracking-[-0.04em] tabular-nums text-foreground"
                data-vis-count={item.value}
              >
                {item.value}
              </span>
              <span className="font-mono text-xs tracking-wide text-muted-foreground">{item.label}</span>
            </div>
          ))}
        </div>
      </div>
    </section>
  )
}

import { useGSAP } from "@gsap/react"
import { gsap } from "gsap"
import { ScrollTrigger } from "gsap/ScrollTrigger"
import { useRef } from "react"
import { useTranslation } from "react-i18next"

gsap.registerPlugin(useGSAP, ScrollTrigger)

export function KineticMarquee() {
  const { t } = useTranslation()
  const rootRef = useRef<HTMLDivElement>(null)
  const rowTop = t("marquee.top")
  const rowBot = t("marquee.bottom")

  useGSAP(
    () => {
      const mm = gsap.matchMedia()
      mm.add("(prefers-reduced-motion: no-preference)", () => {
        gsap.fromTo(
          ".mq-top",
          { xPercent: 0 },
          {
            xPercent: -18,
            ease: "none",
            scrollTrigger: {
              trigger: rootRef.current,
              start: "top bottom",
              end: "bottom top",
              scrub: 0.8,
            },
          },
        )
        gsap.fromTo(
          ".mq-bot",
          { xPercent: -18 },
          {
            xPercent: 0,
            ease: "none",
            scrollTrigger: {
              trigger: rootRef.current,
              start: "top bottom",
              end: "bottom top",
              scrub: 0.8,
            },
          },
        )
      })
      return () => mm.revert()
    },
    { scope: rootRef },
  )

  return (
    <div
      ref={rootRef}
      className="relative z-10 overflow-clip border-y border-border bg-stage/78 py-7 backdrop-blur-md select-none"
      aria-hidden="true"
    >
      <div className="flex flex-col gap-3">
        <div className="mq-top flex whitespace-nowrap font-display text-[clamp(24px,2.4vw,42px)] font-medium tracking-[-0.03em] text-foreground/85 will-change-transform">
          <span>{rowTop}</span>
          <span>{rowTop}</span>
        </div>
        <div className="mq-bot flex whitespace-nowrap font-mono text-[clamp(14px,1.2vw,20px)] tracking-[0.06em] text-muted-foreground will-change-transform">
          <span>{rowBot}</span>
          <span>{rowBot}</span>
        </div>
      </div>
    </div>
  )
}

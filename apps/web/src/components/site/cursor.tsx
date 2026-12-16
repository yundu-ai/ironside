import { useGSAP } from "@gsap/react"
import gsap from "gsap"
import { useRef } from "react"

export function SmoothCursor() {
  const dotRef = useRef<HTMLDivElement>(null)
  const ringRef = useRef<HTMLDivElement>(null)
  const labelRef = useRef<HTMLSpanElement>(null)

  useGSAP(() => {
    const dot = dotRef.current
    const ring = ringRef.current
    const label = labelRef.current
    if (!dot || !ring || !label) return

    const mm = gsap.matchMedia()
    mm.add("(hover: hover) and (pointer: fine) and (prefers-reduced-motion: no-preference)", () => {
      gsap.set([dot, ring], { xPercent: -50, yPercent: -50, autoAlpha: 0 })

      const dotX = gsap.quickTo(dot, "x", { duration: 0.14, ease: "power3.out" })
      const dotY = gsap.quickTo(dot, "y", { duration: 0.14, ease: "power3.out" })
      const ringX = gsap.quickTo(ring, "x", { duration: 0.42, ease: "power3.out" })
      const ringY = gsap.quickTo(ring, "y", { duration: 0.42, ease: "power3.out" })

      let visible = false

      function onMove(e: PointerEvent) {
        if (e.pointerType !== "mouse") return
        if (!visible) {
          visible = true
          gsap.to([dot, ring], { autoAlpha: 1, duration: 0.25 })
        }
        dotX(e.clientX)
        dotY(e.clientY)
        ringX(e.clientX)
        ringY(e.clientY)

        const target = e.target instanceof HTMLElement ? e.target.closest<HTMLElement>("[data-cursor]") : null
        if (target && ring && label) {
          label.textContent = target.dataset.cursor || ""
          gsap.to(ring, {
            scale: target.dataset.cursor ? 2.4 : 1.5,
            borderColor: "rgba(255, 74, 31, 0.85)",
            backgroundColor: target.dataset.cursor ? "rgba(7, 8, 11, 0.72)" : "transparent",
            duration: 0.28,
            ease: "power3.out",
          })
        } else if (ring && label) {
          label.textContent = ""
          gsap.to(ring, {
            scale: 1,
            borderColor: "rgba(242, 244, 248, 0.28)",
            backgroundColor: "transparent",
            duration: 0.28,
            ease: "power3.out",
          })
        }
      }

      function onLeave() {
        visible = false
        gsap.to([dot, ring], { autoAlpha: 0, duration: 0.2 })
      }

      window.addEventListener("pointermove", onMove, { passive: true })
      document.addEventListener("mouseleave", onLeave)
      return () => {
        window.removeEventListener("pointermove", onMove)
        document.removeEventListener("mouseleave", onLeave)
      }
    })
    return () => mm.revert()
  })

  return (
    <div className="pointer-events-none fixed inset-0 z-50 hidden lg:block" aria-hidden="true">
      <div
        ref={dotRef}
        className="fixed top-0 left-0 size-1.5 rounded-full bg-primary opacity-0 will-change-transform"
      />
      <div
        ref={ringRef}
        className="fixed top-0 left-0 flex size-9 items-center justify-center rounded-full border border-foreground/30 opacity-0 will-change-transform"
      >
        <span ref={labelRef} className="scale-[0.42] font-mono text-[11px] tracking-widest text-foreground uppercase" />
      </div>
    </div>
  )
}

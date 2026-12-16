import { useGSAP } from "@gsap/react"
import { gsap } from "gsap"
import { type ReactNode, useRef } from "react"

interface MagneticProps {
  children: ReactNode
  strength?: number
  className?: string
}

export function Magnetic({ children, strength = 0.24, className }: MagneticProps) {
  const ref = useRef<HTMLDivElement>(null)

  useGSAP(
    () => {
      const el = ref.current
      if (!el) return
      const mm = gsap.matchMedia()
      mm.add("(hover: hover) and (pointer: fine) and (prefers-reduced-motion: no-preference)", () => {
        const xTo = gsap.quickTo(el, "x", { duration: 0.45, ease: "power3.out" })
        const yTo = gsap.quickTo(el, "y", { duration: 0.45, ease: "power3.out" })

        function onMove(e: PointerEvent) {
          if (!el) return
          const r = el.getBoundingClientRect()
          const dx = (e.clientX - (r.left + r.width / 2)) * strength
          const dy = (e.clientY - (r.top + r.height / 2)) * strength
          xTo(dx)
          yTo(dy)
        }

        function onLeave() {
          xTo(0)
          yTo(0)
        }

        el.addEventListener("pointermove", onMove, { passive: true })
        el.addEventListener("pointerleave", onLeave, { passive: true })
        return () => {
          el.removeEventListener("pointermove", onMove)
          el.removeEventListener("pointerleave", onLeave)
        }
      })
      return () => mm.revert()
    },
    { scope: ref },
  )

  return (
    <div ref={ref} className={className}>
      {children}
    </div>
  )
}

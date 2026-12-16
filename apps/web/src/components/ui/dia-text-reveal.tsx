import { cn } from "cn"
import { gsap } from "gsap"
import type { HTMLAttributes } from "react"
import { useEffect, useRef } from "react"

const DEFAULT_COLORS = ["#8ea8cc", "#ff4a1f", "#ffb088", "#eef3fa"]
const BAND_HALF = 18
const SWEEP_START = -BAND_HALF
const SWEEP_END = 100 + BAND_HALF

function buildSweepGradient(pos: number, colors: readonly string[], textColor: string, dimColor: string) {
  const bandStart = pos - BAND_HALF
  const bandEnd = pos + BAND_HALF

  if (bandStart >= 100) {
    return `linear-gradient(90deg, ${textColor}, ${textColor})`
  }

  const n = colors.length
  const parts: string[] = []

  if (bandStart > 0) {
    parts.push(`${textColor} 0%`, `${textColor} ${bandStart.toFixed(2)}%`)
  }

  colors.forEach((color, idx) => {
    const pct = n === 1 ? pos : bandStart + (idx / (n - 1)) * BAND_HALF * 2
    parts.push(`${color} ${pct.toFixed(2)}%`)
  })

  if (bandEnd < 100) {
    parts.push(`${dimColor} ${bandEnd.toFixed(2)}%`, `${dimColor} 100%`)
  }

  return `linear-gradient(90deg, ${parts.join(", ")})`
}

export interface DiaTextRevealProps extends Omit<HTMLAttributes<HTMLSpanElement>, "children"> {
  text: string
  colors?: readonly string[]
  textColor?: string
  dimColor?: string
  duration?: number
  delay?: number
  startOnView?: boolean
  once?: boolean
}

export function DiaTextReveal({
  text,
  colors = DEFAULT_COLORS,
  textColor = "var(--foreground)",
  dimColor = "rgb(242 244 248 / 0.48)",
  duration = 1.15,
  delay = 0,
  startOnView = true,
  once = true,
  className,
  style,
  ...props
}: DiaTextRevealProps) {
  const spanRef = useRef<HTMLSpanElement>(null)

  useEffect(() => {
    const el = spanRef.current
    if (!el) return

    const reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)").matches
    if (reducedMotion) {
      el.style.backgroundImage = `linear-gradient(90deg, ${textColor}, ${textColor})`
      el.dataset.revealState = "done"
      return
    }

    let tween: gsap.core.Tween | null = null
    let played = false

    function playSweep() {
      if (!el || (once && played)) return
      played = true
      const proxy = { pos: SWEEP_START }
      el.dataset.revealState = "sweeping"
      el.style.backgroundImage = buildSweepGradient(SWEEP_START, colors, textColor, dimColor)
      tween?.kill()
      tween = gsap.to(proxy, {
        pos: SWEEP_END,
        duration,
        delay,
        ease: "power3.inOut",
        onUpdate: () => {
          el.style.backgroundImage = buildSweepGradient(proxy.pos, colors, textColor, dimColor)
        },
        onComplete: () => {
          el.style.backgroundImage = `linear-gradient(90deg, ${textColor}, ${textColor})`
          el.dataset.revealState = "done"
        },
      })
    }

    if (!startOnView || typeof IntersectionObserver === "undefined") {
      playSweep()
      return () => {
        tween?.kill()
      }
    }

    const observer = new IntersectionObserver(
      (entries) => {
        if (entries.some((entry) => entry.isIntersecting)) {
          playSweep()
          if (once) observer.disconnect()
        }
      },
      { threshold: 0.2 },
    )
    observer.observe(el)

    return () => {
      observer.disconnect()
      tween?.kill()
    }
  }, [colors, delay, dimColor, duration, once, startOnView, textColor])

  return (
    <span
      ref={spanRef}
      className={cn("inline-block bg-clip-text pb-[0.14em] text-transparent", className)}
      style={{
        WebkitBackgroundClip: "text",
        backgroundImage: `linear-gradient(90deg, ${textColor}, ${textColor})`,
        ...style,
      }}
      {...props}
    >
      {text}
    </span>
  )
}

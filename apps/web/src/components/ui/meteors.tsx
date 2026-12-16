import { cn } from "cn"
import type { CSSProperties } from "react"

export interface MeteorsProps {
  number?: number
  minDelay?: number
  maxDelay?: number
  minDuration?: number
  maxDuration?: number
  angle?: number
  className?: string
}

// Golden-ratio quasirandom scatter keeps SSR and client hydration identical with natural spacing.
function frac(n: number) {
  return n - Math.floor(n)
}

export function Meteors({
  number = 10,
  minDelay = 0.4,
  maxDelay = 6.5,
  minDuration = 3.5,
  maxDuration = 8.5,
  angle = 215,
  className,
}: MeteorsProps) {
  const items = Array.from({ length: number }, (_, idx) => {
    const leftPct = 8 + frac((idx + 1) * 0.6180339887) * 90
    const topPct = -6 + frac((idx + 1) * 0.3819660113) * 44
    const delaySec = minDelay + frac((idx + 3) * 0.7548776662) * (maxDelay - minDelay)
    const durationSec = minDuration + frac((idx + 5) * 0.5698402909) * (maxDuration - minDuration)
    const warm = idx % 3 === 0

    return {
      id: `meteor-${idx}`,
      warm,
      style: {
        "--angle": `${-angle}deg`,
        top: `${topPct.toFixed(1)}%`,
        left: `${leftPct.toFixed(1)}%`,
        animationDelay: `${delaySec.toFixed(2)}s`,
        animationDuration: `${durationSec.toFixed(2)}s`,
      } as CSSProperties,
    }
  })

  return (
    <div aria-hidden="true" className="pointer-events-none absolute inset-0 overflow-hidden">
      {items.map((item) => (
        <span
          key={item.id}
          style={item.style}
          className={cn(
            "motion-safe:animate-meteor pointer-events-none absolute size-0.5 rotate-(--angle) rounded-full opacity-0",
            item.warm
              ? "bg-primary/90 shadow-[0_0_6px_1px_rgba(255,74,31,0.45)]"
              : "bg-slate-300/80 shadow-[0_0_4px_1px_rgba(216,226,240,0.3)]",
            className,
          )}
        >
          <span
            className={cn(
              "pointer-events-none absolute top-1/2 -z-10 h-px w-16 -translate-y-1/2 bg-linear-to-r to-transparent",
              item.warm ? "from-primary/70" : "from-slate-300/55",
            )}
          />
        </span>
      ))}
    </div>
  )
}

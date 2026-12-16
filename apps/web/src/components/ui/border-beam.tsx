import { cn } from "cn"
import type { CSSProperties } from "react"

export interface BorderBeamProps {
  size?: number
  duration?: number
  delay?: number
  colorFrom?: string
  colorTo?: string
  className?: string
  style?: CSSProperties
  reverse?: boolean
  initialOffset?: number
  borderWidth?: number
}

export function BorderBeam({
  className,
  size = 120,
  delay = 0,
  duration = 8,
  colorFrom = "#ff4a1f",
  colorTo = "#9fb4d1",
  style,
  reverse = false,
  initialOffset = 0,
  borderWidth = 1,
}: BorderBeamProps) {
  const from = reverse ? `${100 - initialOffset}%` : `${initialOffset}%`
  const to = reverse ? `${-initialOffset}%` : `${100 + initialOffset}%`

  return (
    <div
      aria-hidden="true"
      className="pointer-events-none absolute inset-0 rounded-[inherit] border-(length:--border-beam-width) border-transparent mask-[linear-gradient(transparent,transparent),linear-gradient(#000,#000)] mask-intersect [mask-clip:padding-box,border-box]"
      style={
        {
          "--border-beam-width": `${borderWidth}px`,
        } as CSSProperties
      }
    >
      <div
        className={cn(
          "motion-safe:animate-border-beam absolute aspect-square bg-linear-to-l from-(--color-from) via-(--color-to) to-transparent",
          className,
        )}
        style={
          {
            width: size,
            offsetPath: `rect(0 auto auto 0 round ${size}px)`,
            "--color-from": colorFrom,
            "--color-to": colorTo,
            "--border-beam-duration": `${duration}s`,
            "--border-beam-delay": `${-delay}s`,
            "--border-beam-from": from,
            "--border-beam-to": to,
            ...style,
          } as CSSProperties
        }
      />
    </div>
  )
}

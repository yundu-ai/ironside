import { cn } from "cn"
import type { CSSProperties } from "react"

export interface AnimatedCircularProgressBarProps {
  max?: number
  min?: number
  value: number
  gaugePrimaryColor?: string
  gaugeSecondaryColor?: string
  showPercent?: boolean
  className?: string
}

export function AnimatedCircularProgressBar({
  max = 100,
  min = 0,
  value = 0,
  gaugePrimaryColor = "var(--primary)",
  gaugeSecondaryColor = "rgb(242 244 248 / 0.14)",
  showPercent = true,
  className,
}: AnimatedCircularProgressBarProps) {
  const span = Math.max(1, max - min)
  const clamped = Math.min(max, Math.max(min, value))
  const currentPercent = Math.round(((clamped - min) / span) * 100)
  const circumference = 2 * Math.PI * 44
  const percentPx = circumference / 100

  return (
    <div
      role="progressbar"
      aria-valuemin={min}
      aria-valuemax={max}
      aria-valuenow={clamped}
      className={cn("relative size-12 font-mono text-xs font-medium tabular-nums", className)}
      style={
        {
          "--circumference": circumference,
          "--percent-to-px": `${percentPx}px`,
          "--gap-percent": "4",
          "--transition-length": "520ms",
          "--percent-to-deg": "3.6deg",
        } as CSSProperties
      }
    >
      <svg fill="none" className="size-full" strokeWidth="2" viewBox="0 0 100 100" aria-hidden="true">
        {currentPercent <= 92 ? (
          <circle
            cx="50"
            cy="50"
            r="44"
            strokeWidth="9"
            strokeDashoffset="0"
            strokeLinecap="round"
            strokeLinejoin="round"
            style={
              {
                stroke: gaugeSecondaryColor,
                "--stroke-percent": Math.max(0, 92 - currentPercent),
                strokeDasharray: "calc(var(--stroke-percent) * var(--percent-to-px)) var(--circumference)",
                transform: "rotate(calc(1turn - 90deg - (var(--gap-percent) * var(--percent-to-deg)))) scaleY(-1)",
                transition: "stroke-dasharray var(--transition-length) ease",
                transformOrigin: "50px 50px",
              } as CSSProperties
            }
          />
        ) : null}
        <circle
          cx="50"
          cy="50"
          r="44"
          strokeWidth="9"
          strokeDashoffset="0"
          strokeLinecap="round"
          strokeLinejoin="round"
          style={
            {
              stroke: gaugePrimaryColor,
              "--stroke-percent": currentPercent,
              strokeDasharray: "calc(var(--stroke-percent) * var(--percent-to-px)) var(--circumference)",
              transition: "stroke-dasharray var(--transition-length) ease, stroke var(--transition-length) ease",
              transform: "rotate(-90deg)",
              transformOrigin: "50px 50px",
            } as CSSProperties
          }
        />
      </svg>
      <span
        data-current-value={currentPercent}
        className="absolute inset-0 m-auto size-fit leading-none text-foreground"
      >
        {showPercent ? `${currentPercent}%` : currentPercent}
      </span>
    </div>
  )
}

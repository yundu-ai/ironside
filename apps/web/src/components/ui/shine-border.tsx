import { cn } from "cn"
import type { CSSProperties, HTMLAttributes } from "react"

const DEFAULT_SHINE_COLORS = ["#ff4a1f", "#9fb4d1", "#ff4a1f"] as const

export interface ShineBorderProps extends HTMLAttributes<HTMLDivElement> {
  borderWidth?: number
  duration?: number
  shineColor?: string | readonly string[]
}

export function ShineBorder({
  borderWidth = 1,
  duration = 14,
  shineColor = DEFAULT_SHINE_COLORS,
  className,
  style,
  ...props
}: ShineBorderProps) {
  const colorList = Array.isArray(shineColor) ? shineColor.join(",") : shineColor

  return (
    <div
      aria-hidden="true"
      style={
        {
          "--border-width": `${borderWidth}px`,
          "--duration": `${duration}s`,
          backgroundImage: `radial-gradient(transparent,transparent, ${colorList},transparent,transparent)`,
          backgroundSize: "300% 300%",
          mask: "linear-gradient(#fff 0 0) content-box, linear-gradient(#fff 0 0)",
          WebkitMask: "linear-gradient(#fff 0 0) content-box, linear-gradient(#fff 0 0)",
          WebkitMaskComposite: "xor",
          maskComposite: "exclude",
          padding: "var(--border-width)",
          ...style,
        } as CSSProperties
      }
      className={cn(
        "motion-safe:animate-shine pointer-events-none absolute inset-0 size-full rounded-[inherit] will-change-[background-position]",
        className,
      )}
      {...props}
    />
  )
}

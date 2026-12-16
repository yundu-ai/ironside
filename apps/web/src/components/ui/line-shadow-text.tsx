import { cn } from "cn"
import type { CSSProperties, HTMLAttributes } from "react"

export interface LineShadowTextProps extends HTMLAttributes<HTMLSpanElement> {
  children: string
  shadowColor?: string
}

export function LineShadowText({
  children,
  shadowColor = "rgb(255 74 31 / 0.55)",
  className,
  style,
  ...props
}: LineShadowTextProps) {
  return (
    <span
      style={{ "--shadow-color": shadowColor, ...style } as CSSProperties}
      className={cn(
        "relative z-0 inline-flex",
        "after:pointer-events-none after:absolute after:top-[0.04em] after:left-[0.04em] after:content-[attr(data-text)]",
        "after:bg-[linear-gradient(45deg,transparent_45%,var(--shadow-color)_45%,var(--shadow-color)_55%,transparent_0)]",
        "after:-z-10 after:bg-size-[0.06em_0.06em] after:bg-clip-text after:text-transparent",
        "motion-safe:after:animate-line-shadow",
        className,
      )}
      data-text={children}
      {...props}
    >
      {children}
    </span>
  )
}

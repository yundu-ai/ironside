import { cn } from "cn"
import type { ComponentProps, CSSProperties } from "react"

type HexColor = `#${string}`

export interface GlareHoverProps extends ComponentProps<"div"> {
  width?: string
  height?: string
  background?: string
  color?: HexColor
  opacity?: number
  angle?: number
  size?: number
  duration?: number
  playOnce?: boolean
}

function parseHexByte(hex: string) {
  return Number.parseInt(hex, 16)
}

function parseHexToRgba(color: HexColor, opacity: number) {
  const hex = color.slice(1)
  if (/^[0-9A-Fa-f]{6}$/.test(hex)) {
    return `rgba(${parseHexByte(hex.slice(0, 2))},${parseHexByte(hex.slice(2, 4))},${parseHexByte(hex.slice(4, 6))},${opacity})`
  }
  if (/^[0-9A-Fa-f]{3}$/.test(hex)) {
    return `rgba(${parseHexByte(`${hex[0]}${hex[0]}`)},${parseHexByte(`${hex[1]}${hex[1]}`)},${parseHexByte(`${hex[2]}${hex[2]}`)},${opacity})`
  }
  return color
}

export function GlareHover({
  background = "transparent",
  children,
  color = "#e8effa",
  opacity = 0.16,
  angle = -35,
  size = 250,
  duration = 680,
  playOnce = false,
  className,
  style,
  width,
  height,
  ...props
}: GlareHoverProps) {
  const rgba = parseHexToRgba(color, opacity)

  const cssVars = {
    "--gh-angle": `${angle}deg`,
    "--gh-duration": `${duration}ms`,
    "--gh-size": `${size}%`,
    "--gh-rgba": rgba,
    background,
    ...style,
    ...(width !== undefined ? { width } : {}),
    ...(height !== undefined ? { height } : {}),
  } as CSSProperties

  return (
    <div
      {...props}
      className={cn(
        "relative overflow-hidden",
        "before:pointer-events-none before:absolute before:inset-0 before:z-10 before:bg-no-repeat before:content-['']",
        "before:bg-[linear-gradient(var(--gh-angle),transparent_58%,var(--gh-rgba)_70%,transparent_82%,transparent_100%)]",
        "before:bg-size-[var(--gh-size)_var(--gh-size),100%_100%]",
        "before:bg-position-[-100%_-100%,0_0]",
        !playOnce && "before:transition-[background-position] before:duration-(--gh-duration) before:ease-in-out",
        playOnce &&
          "before:transition-none hover:before:transition-[background-position] hover:before:duration-(--gh-duration)",
        "hover:before:bg-position-[100%_100%,0_0]",
        className,
      )}
      style={cssVars}
    >
      {children}
    </div>
  )
}

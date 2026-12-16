import { cn } from "cn"
import type { CSSProperties, PointerEvent, ReactNode } from "react"
import { useRef } from "react"

export interface MagicCardProps {
  children?: ReactNode
  className?: string
  contentClassName?: string
  gradientSize?: number
  gradientColor?: string
  gradientOpacity?: number
  gradientFrom?: string
  gradientTo?: string
}

export function MagicCard({
  children,
  className,
  contentClassName,
  gradientSize = 240,
  gradientColor = "rgb(255 74 31 / 0.14)",
  gradientOpacity = 1,
  gradientFrom = "var(--primary)",
  gradientTo = "#8ea8cc",
}: MagicCardProps) {
  const cardRef = useRef<HTMLDivElement>(null)

  function handlePointerMove(event: PointerEvent<HTMLDivElement>) {
    const node = cardRef.current
    if (!node) return
    const rect = node.getBoundingClientRect()
    node.style.setProperty("--mc-x", `${event.clientX - rect.left}px`)
    node.style.setProperty("--mc-y", `${event.clientY - rect.top}px`)
  }

  function handlePointerLeave() {
    const node = cardRef.current
    if (!node) return
    node.style.setProperty("--mc-x", `${-gradientSize}px`)
    node.style.setProperty("--mc-y", `${-gradientSize}px`)
  }

  return (
    <div
      ref={cardRef}
      onPointerMove={handlePointerMove}
      onPointerLeave={handlePointerLeave}
      style={
        {
          "--mc-x": `${-gradientSize}px`,
          "--mc-y": `${-gradientSize}px`,
          "--mc-size": `${gradientSize}px`,
          "--mc-from": gradientFrom,
          "--mc-to": gradientTo,
          "--mc-spot": gradientColor,
          "--mc-spot-opacity": gradientOpacity,
          background:
            "linear-gradient(var(--card) 0 0) padding-box, radial-gradient(var(--mc-size) circle at var(--mc-x) var(--mc-y), var(--mc-from), var(--mc-to), var(--border) 100%) border-box",
        } as CSSProperties
      }
      className={cn(
        "group/magic relative isolate overflow-hidden rounded-xl border border-transparent transition-transform duration-200",
        className,
      )}
    >
      <div className="pointer-events-none absolute inset-px z-10 rounded-[inherit] bg-card" aria-hidden="true" />
      <div
        aria-hidden="true"
        className="pointer-events-none absolute inset-px z-20 rounded-[inherit] opacity-0 transition-opacity duration-300 group-hover/magic:opacity-(--mc-spot-opacity)"
        style={{
          background:
            "radial-gradient(var(--mc-size) circle at var(--mc-x) var(--mc-y), var(--mc-spot), transparent 100%)",
        }}
      />
      <div className={cn("relative z-30 h-full", contentClassName)}>{children}</div>
    </div>
  )
}

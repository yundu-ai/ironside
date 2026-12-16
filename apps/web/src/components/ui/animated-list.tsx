import { cn } from "cn"
import type { ComponentPropsWithoutRef, ReactElement, ReactNode } from "react"
import { Children, isValidElement, useEffect, useState } from "react"

export function AnimatedListItem({ children, className }: { children: ReactNode; className?: string }) {
  return <div className={cn("motion-safe:animate-list-item-in w-full", className)}>{children}</div>
}

export interface AnimatedListProps extends ComponentPropsWithoutRef<"div"> {
  children: ReactNode
  delay?: number
  progressive?: boolean
}

export function AnimatedList({
  children,
  className,
  delay = 900,
  progressive = false,
  ...props
}: AnimatedListProps) {
  const childrenArray = Children.toArray(children)
  const [visibleCount, setVisibleCount] = useState(progressive ? 1 : childrenArray.length)

  useEffect(() => {
    if (!progressive || visibleCount >= childrenArray.length) return
    const timer = window.setTimeout(() => {
      setVisibleCount((prev) => Math.min(childrenArray.length, prev + 1))
    }, delay)
    return () => window.clearTimeout(timer)
  }, [childrenArray.length, delay, progressive, visibleCount])

  const itemsToShow = progressive ? childrenArray.slice(0, visibleCount).toReversed() : childrenArray

  return (
    <div className={cn("flex flex-col gap-2", className)} {...props}>
      {itemsToShow.map((item) => {
        const key = isValidElement(item) ? ((item as ReactElement).key ?? String(item.type)) : String(item)
        return <AnimatedListItem key={key}>{item}</AnimatedListItem>
      })}
    </div>
  )
}

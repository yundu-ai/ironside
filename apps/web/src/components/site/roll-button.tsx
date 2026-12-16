import { ArrowRightIcon } from "@phosphor-icons/react"
import { Link } from "@tanstack/react-router"
import { cn } from "cn"

import { Magnetic } from "@/components/site/magnetic"

interface RollButtonProps {
  label: string
  to?: "/docs" | "/"
  href?: string
  variant?: "primary" | "outline" | "xl"
  className?: string
}

export function RollButton({ label, to, href, variant = "primary", className }: RollButtonProps) {
  const baseCls = cn(
    "roll-btn group inline-flex items-center justify-between gap-3 rounded-full border font-sans font-medium no-underline transition-[background-color,border-color,color] duration-300",
    variant === "primary" &&
      "h-12 border-primary bg-primary px-6 text-[15px] text-primary-foreground hover:bg-foreground hover:border-foreground hover:text-background",
    variant === "outline" &&
      "h-12 border-foreground/22 bg-background/85 px-6 text-[15px] text-foreground hover:border-foreground hover:bg-foreground hover:text-background",
    variant === "xl" &&
      "h-16 w-full rounded-full border-primary bg-primary px-7 text-xl text-primary-foreground hover:bg-foreground hover:border-foreground hover:text-background sm:h-22 sm:px-10 sm:text-3xl",
    className,
  )

  const inner = (
    <>
      <span className="flex items-center gap-3">
        <span
          className={cn(
            "size-1.5 rounded-full transition-transform duration-300 group-hover:scale-0",
            variant === "outline" ? "bg-primary" : "bg-current",
          )}
          aria-hidden="true"
        />
        <span className="roll-btn__track">
          <span className="roll-btn__line roll-btn__line--main">{label}</span>
          <span className="roll-btn__line roll-btn__line--clone" aria-hidden="true">
            {label}
          </span>
        </span>
      </span>
      <ArrowRightIcon
        className="size-4 transition-transform duration-300 group-hover:translate-x-1"
        weight="bold"
        aria-hidden="true"
      />
    </>
  )

  return (
    <Magnetic strength={variant === "xl" ? 0.08 : 0.22} className={variant === "xl" ? "w-full" : undefined}>
      {to ? (
        <Link to={to} className={baseCls} data-cursor="">
          {inner}
        </Link>
      ) : (
        <a href={href} className={baseCls} data-cursor="">
          {inner}
        </a>
      )}
    </Magnetic>
  )
}

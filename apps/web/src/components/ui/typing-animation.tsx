import { cn } from "cn"
import type { HTMLAttributes } from "react"
import { useEffect, useMemo, useRef, useState } from "react"

export interface TypingAnimationProps extends Omit<HTMLAttributes<HTMLSpanElement>, "children"> {
  children?: string
  words?: readonly string[]
  typeSpeed?: number
  deleteSpeed?: number
  delay?: number
  pauseDelay?: number
  loop?: boolean
  startOnView?: boolean
  showCursor?: boolean
  blinkCursor?: boolean
  cursorStyle?: "line" | "block" | "underscore"
}

interface TypingState {
  sourceKey: string
  wordIndex: number
  charIndex: number
  phase: "typing" | "pause" | "deleting"
}

function getCursorChar(style: "line" | "block" | "underscore") {
  switch (style) {
    case "block":
      return "▌"
    case "underscore":
      return "_"
    case "line":
    default:
      return "|"
  }
}

export function TypingAnimation({
  children,
  words,
  className,
  typeSpeed = 48,
  deleteSpeed,
  delay = 180,
  pauseDelay = 1900,
  loop = true,
  startOnView = true,
  showCursor = true,
  blinkCursor = true,
  cursorStyle = "block",
  ...props
}: TypingAnimationProps) {
  const wordsList = useMemo(() => words ?? (children ? [children] : []), [children, words])
  const sourceKey = wordsList.join("\u0000")
  const hasMultipleWords = wordsList.length > 1
  const actualDeleteSpeed = deleteSpeed ?? Math.max(20, Math.round(typeSpeed / 2))

  const rootRef = useRef<HTMLSpanElement>(null)
  const [inView, setInView] = useState(!startOnView)
  const [reducedMotion, setReducedMotion] = useState(false)
  const [state, setState] = useState<TypingState>(() => ({
    sourceKey,
    wordIndex: 0,
    charIndex: 0,
    phase: "typing",
  }))

  const activeState: TypingState =
    state.sourceKey === sourceKey ? state : { sourceKey, wordIndex: 0, charIndex: 0, phase: "typing" }

  useEffect(() => {
    const mq = window.matchMedia("(prefers-reduced-motion: reduce)")
    const onChange = () => setReducedMotion(mq.matches)
    onChange()
    mq.addEventListener("change", onChange)
    return () => mq.removeEventListener("change", onChange)
  }, [])

  useEffect(() => {
    if (!startOnView || typeof IntersectionObserver === "undefined") return
    const el = rootRef.current
    if (!el) return

    const observer = new IntersectionObserver(
      (entries) => {
        if (entries.some((entry) => entry.isIntersecting)) {
          setInView(true)
          observer.disconnect()
        }
      },
      { threshold: 0.25 },
    )
    observer.observe(el)
    return () => observer.disconnect()
  }, [startOnView])

  useEffect(() => {
    if (reducedMotion || !inView || wordsList.length === 0) return

    const isInitial = activeState.wordIndex === 0 && activeState.charIndex === 0 && activeState.phase === "typing"
    const waitMs =
      isInitial && delay > 0
        ? delay
        : activeState.phase === "typing"
          ? typeSpeed
          : activeState.phase === "deleting"
            ? actualDeleteSpeed
            : pauseDelay

    const timer = window.setTimeout(() => {
      setState((prev): TypingState => {
        const cur: TypingState =
          prev.sourceKey === sourceKey ? prev : { sourceKey, wordIndex: 0, charIndex: 0, phase: "typing" }
        const word = wordsList[cur.wordIndex] ?? ""
        const chars = Array.from(word)

        if (cur.phase === "typing") {
          if (cur.charIndex < chars.length) {
            return { ...cur, charIndex: cur.charIndex + 1 }
          }
          const isLast = cur.wordIndex === wordsList.length - 1
          if (hasMultipleWords || loop) {
            if (!isLast || loop) return { ...cur, phase: "pause" }
          }
          return cur
        }

        if (cur.phase === "pause") {
          return { ...cur, phase: "deleting" }
        }

        if (cur.charIndex > 0) {
          return { ...cur, charIndex: cur.charIndex - 1 }
        }
        return {
          sourceKey,
          wordIndex: (cur.wordIndex + 1) % wordsList.length,
          charIndex: 0,
          phase: "typing",
        }
      })
    }, waitMs)

    return () => window.clearTimeout(timer)
  }, [
    activeState.charIndex,
    activeState.phase,
    activeState.wordIndex,
    actualDeleteSpeed,
    delay,
    hasMultipleWords,
    inView,
    loop,
    pauseDelay,
    reducedMotion,
    sourceKey,
    typeSpeed,
    wordsList,
  ])

  const activeWord = wordsList[activeState.wordIndex] ?? ""
  const displayedText = reducedMotion ? (wordsList[0] ?? "") : Array.from(activeWord).slice(0, activeState.charIndex).join("")
  const isComplete =
    reducedMotion ||
    (!loop &&
      activeState.wordIndex === wordsList.length - 1 &&
      activeState.charIndex >= Array.from(activeWord).length &&
      activeState.phase !== "deleting")
  const shouldShowCursor = showCursor && !isComplete

  return (
    <span ref={rootRef} className={cn("inline-flex items-baseline", className)} {...props}>
      <span>{displayedText}</span>
      {shouldShowCursor ? (
        <span
          aria-hidden="true"
          className={cn("ms-0.5 inline-block text-primary", blinkCursor && "animate-blink-cursor")}
        >
          {getCursorChar(cursorStyle)}
        </span>
      ) : null}
    </span>
  )
}

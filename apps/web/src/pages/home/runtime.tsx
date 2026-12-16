import { useGSAP } from "@gsap/react"
import { ArrowRightIcon, CheckIcon } from "@phosphor-icons/react"
import { Link } from "@tanstack/react-router"
import { cn } from "cn"
import { gsap } from "gsap"
import { ScrollTrigger } from "gsap/ScrollTrigger"
import { useRef, useState } from "react"
import { useTranslation } from "react-i18next"

import { Badge } from "@/components/ui/badge"
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs"

import SHARED_CODE_SNIPPET from "./todo-app.rs?raw"

gsap.registerPlugin(useGSAP, ScrollTrigger)

type FilterKey = "all" | "active" | "done"

const FILTER_KEYS: ReadonlyArray<FilterKey> = ["all", "active", "done"]

export function RuntimeAppFrameSection() {
  const { t } = useTranslation()
  const sectionRef = useRef<HTMLElement>(null)
  const initialTodos = t("runtime.initialTodos", { returnObjects: true })
  const filterLabels = t("runtime.filters", { returnObjects: true })

  const [doneById, setDoneById] = useState<Record<number, boolean>>(() =>
    Object.fromEntries(initialTodos.map((item) => [item.id, item.done])),
  )
  const [filter, setFilter] = useState<FilterKey>("all")

  useGSAP(
    () => {
      const mm = gsap.matchMedia()
      mm.add("(prefers-reduced-motion: no-preference)", () => {
        gsap.from(".rt-window", {
          y: 52,
          scale: 0.97,
          autoAlpha: 0,
          duration: 1.0,
          ease: "power3.out",
          scrollTrigger: {
            trigger: ".rt-window",
            start: "top 84%",
            once: true,
          },
        })
      })
      return () => mm.revert()
    },
    { scope: sectionRef },
  )

  function toggleTodo(id: number, defaultDone: boolean) {
    setDoneById((prev) => ({
      ...prev,
      [id]: !(prev[id] ?? defaultDone),
    }))
  }

  const todos = initialTodos.map((item) => ({
    id: item.id,
    title: item.title,
    done: doneById[item.id] ?? item.done,
  }))
  const remaining = todos.filter((item) => !item.done).length
  const visible = todos.filter((item) => {
    if (filter === "active") return !item.done
    if (filter === "done") return item.done
    return true
  })

  return (
    <section
      ref={sectionRef}
      id="runtime"
      className="relative bg-background py-24 sm:py-32"
      aria-labelledby="runtime-h"
    >
      <div className="wrap flex flex-col gap-10">
        <div className="grid grid-cols-12 items-end gap-6">
          <div className="col-span-12 flex flex-col gap-3 lg:col-span-7">
            <span className="font-mono text-xs tracking-[0.16em] text-primary">{t("runtime.eyebrow")}</span>
            <h2
              id="runtime-h"
              className="text-[clamp(34px,3.8vw+14px,64px)] leading-[1.0] font-normal tracking-[-0.04em]"
            >
              {t("runtime.title")}
            </h2>
          </div>
          <div className="col-span-12 flex flex-col items-start gap-2 lg:col-span-4 lg:col-start-9">
            <p className="text-base leading-relaxed text-muted-foreground">{t("runtime.subtitle")}</p>
            <Link className="iron-link" to="/docs/$slug" params={{ slug: "backends" }}>
              <span>{t("runtime.cta")}</span>
              <ArrowRightIcon className="iron-arrow size-4" aria-hidden="true" />
            </Link>
          </div>
        </div>

        <div
          className="rt-window overflow-hidden rounded-2xl border border-border bg-stage shadow-2xl"
          role="region"
          aria-label={t("runtime.windowAriaLabel")}
        >
          <Tabs defaultValue="dual" className="flex flex-col gap-0">
            <div className="flex flex-wrap items-center justify-between gap-3 border-b border-border bg-surface/65 px-5 py-3">
              <span className="font-mono text-xs tracking-wide text-foreground">
                TodoApp · Signal&lt;Vec&lt;TodoItem&gt;&gt;
              </span>
              <TabsList className="h-9 bg-background">
                <TabsTrigger value="dual" className="px-3 font-mono text-xs">
                  {t("runtime.tabDual")}
                </TabsTrigger>
                <TabsTrigger value="rust" className="px-3 font-mono text-xs">
                  todo_app/mod.rs
                </TabsTrigger>
              </TabsList>
            </div>

            <TabsContent value="dual" className="grid grid-cols-1 md:grid-cols-2">
              <div className="flex flex-col gap-4 p-6 sm:p-8">
                <div className="flex items-center justify-between">
                  <span className="font-mono text-xs text-muted-foreground">wgpu · cosmic-text</span>
                  <Badge variant="accent">{t("runtime.activeBadge", { count: remaining })}</Badge>
                </div>

                <div className="flex items-center gap-2">
                  {FILTER_KEYS.map((key) => (
                    <button
                      key={key}
                      type="button"
                      onClick={() => setFilter(key)}
                      className={cn(
                        "min-h-8 cursor-pointer rounded-full border px-3.5 font-mono text-xs transition-colors",
                        filter === key
                          ? "border-foreground bg-foreground text-background"
                          : "border-border bg-transparent text-muted-foreground hover:text-foreground",
                      )}
                    >
                      {filterLabels[key]}
                    </button>
                  ))}
                </div>

                <div className="flex flex-col gap-2">
                  {visible.map((item) => (
                    <button
                      key={item.id}
                      type="button"
                      onClick={() => toggleTodo(item.id, item.done)}
                      className="flex min-h-11 w-full cursor-pointer items-center gap-3 rounded-lg border border-border bg-card px-4 py-2.5 text-left text-sm text-foreground transition-colors hover:border-input"
                    >
                      <span
                        className={cn(
                          "grid size-4 shrink-0 place-items-center rounded-xs border",
                          item.done
                            ? "border-primary bg-primary text-primary-foreground"
                            : "border-input bg-transparent",
                        )}
                        aria-hidden="true"
                      >
                        {item.done ? <CheckIcon size={12} weight="bold" /> : null}
                      </span>
                      <span className={cn("truncate", item.done && "text-muted-foreground line-through")}>
                        {item.title}
                      </span>
                    </button>
                  ))}
                </div>
              </div>

              <div className="flex flex-col justify-between gap-4 border-t border-border bg-[#030406] p-6 font-mono text-[13px] sm:p-8 md:border-t-0 md:border-l">
                <div className="flex flex-col gap-3">
                  <div className="flex items-center justify-between text-xs text-muted-foreground">
                    <span>crossterm · CellBuffer</span>
                    <span>80x24</span>
                  </div>
                  <div className="rounded-md border border-dashed border-border/80 bg-[#05070b] p-4 leading-relaxed text-foreground/95">
                    <div className="flex items-center justify-between gap-3">
                      <span>{t("runtime.terminalTitle")}</span>
                      <span className="text-primary">[{t("runtime.terminalActive", { count: remaining })}]</span>
                    </div>
                    <div className="mt-0.5 text-muted-foreground">
                      {t("runtime.terminalFilter", { filter: filterLabels[filter] })}
                    </div>
                    <div className="my-2.5 border-t border-dashed border-border/80" />
                    <ul className="m-0 flex list-none flex-col gap-1 p-0">
                      {visible.map((item) => (
                        <li key={item.id} className="flex items-baseline gap-2">
                          <span className={item.done ? "text-primary" : "text-muted-foreground"}>
                            [{item.done ? "x" : "\u00A0"}]
                          </span>
                          <span className={cn("truncate", item.done && "text-muted-foreground")}>{item.title}</span>
                        </li>
                      ))}
                    </ul>
                  </div>
                </div>
                <span className="text-xs text-muted-foreground">{t("runtime.terminalFooter")}</span>
              </div>
            </TabsContent>

            <TabsContent value="rust" className="bg-[#030406] p-6 sm:p-8">
              <pre className="m-0 overflow-x-auto font-mono text-sm leading-relaxed text-foreground">
                <code>{SHARED_CODE_SNIPPET}</code>
              </pre>
            </TabsContent>
          </Tabs>
        </div>
      </div>
    </section>
  )
}

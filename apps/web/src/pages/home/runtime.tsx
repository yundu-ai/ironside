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

import { sceneState } from "./scene-state"
import SHARED_CODE_SNIPPET from "./todo-app.rs?raw"

gsap.registerPlugin(useGSAP, ScrollTrigger)

interface WorkspaceEntry {
  id: string
  path: string
  layer: string
  tag: string
}

const WORKSPACE_ENTRIES: WorkspaceEntry[] = [
  { id: "reactivity", path: "crates/reactivity", layer: "L1", tag: "Signal" },
  { id: "core", path: "crates/core", layer: "L2", tag: "Semantic" },
  { id: "kernel", path: "crates/kernel", layer: "L3", tag: "Kernel" },
  { id: "engine", path: "crates/engine", layer: "L3", tag: "Taffy" },
  { id: "platform", path: "crates/platform", layer: "L4", tag: "Island" },
  { id: "render-gpu", path: "crates/render-gpu", layer: "L4", tag: "wgpu" },
  { id: "render-terminal", path: "crates/render-terminal", layer: "L4", tag: "Cell" },
  { id: "plugins", path: "crates/plugins", layer: "L4", tag: "Plugin" },
  { id: "protocol", path: "crates/protocol", layer: "L4", tag: "MCP" },
  { id: "ui", path: "crates/ui", layer: "L5", tag: "Facade" },
  { id: "todo-agent", path: "examples/todo-agent.rs", layer: "EX", tag: "Agent" },
  { id: "todo-gpu", path: "examples/todo-list-gpu.rs", layer: "EX", tag: "GPU" },
  { id: "todo-term", path: "examples/todo-list.rs", layer: "EX", tag: "TUI" },
]

const INITIAL_DONE_STATE: Record<number, boolean> = {
  1: true,
  2: false,
  3: false,
  4: false,
}

function displayWidth(text: string): number {
  let width = 0
  for (const ch of text) {
    const code = ch.codePointAt(0) ?? 0
    width += code >= 0x1100 ? 2 : 1
  }
  return width
}

function padDisplayEnd(text: string, targetCols: number): string {
  const gap = Math.max(0, targetCols - displayWidth(text))
  return `${text}${" ".repeat(gap)}`
}

export function RuntimeAppFrameSection() {
  const { t } = useTranslation()
  const sectionRef = useRef<HTMLElement>(null)
  const [selectedCrate, setSelectedCrate] = useState("todo-gpu")
  const [doneById, setDoneById] = useState<Record<number, boolean>>(INITIAL_DONE_STATE)
  const [filter, setFilter] = useState<"all" | "active" | "done">("all")

  useGSAP(
    () => {
      const mm = gsap.matchMedia()
      mm.add("(prefers-reduced-motion: no-preference)", () => {
        // Gently dim and center the 3D scene behind the live workbench
        gsap.to(sceneState, {
          offsetX: 0.0,
          explode: 0.22,
          cellMorph: 0.35,
          dim: 0.62,
          camDist: 4.4,
          ease: "none",
          scrollTrigger: {
            trigger: sectionRef.current,
            start: "top 85%",
            end: "top 20%",
            scrub: 1,
          },
        })

        // Masked display title + workbench 3D lift entrance
        gsap.from(".rt-head", {
          y: 36,
          autoAlpha: 0,
          duration: 0.85,
          stagger: 0.08,
          ease: "power3.out",
          scrollTrigger: {
            trigger: sectionRef.current,
            start: "top 78%",
            once: true,
          },
        })

        gsap.from(".rt-window", {
          y: 56,
          scale: 0.975,
          autoAlpha: 0,
          duration: 0.95,
          ease: "power3.out",
          scrollTrigger: {
            trigger: ".rt-window",
            start: "top 82%",
            once: true,
          },
        })
      })
      return () => mm.revert()
    },
    { scope: sectionRef },
  )

  function toggleTodo(id: number) {
    setDoneById((prev) => ({ ...prev, [id]: !prev[id] }))
  }

  const todoTemplates = t("runtime.initialTodos", { returnObjects: true })
  const todos = todoTemplates.map((item) => ({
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

  const filterLabels = t("runtime.filters", { returnObjects: true })
  const terminalHeaderLeft = t("runtime.terminalTitle")
  const terminalHeaderRight = `[${t("runtime.terminalActive", { count: remaining })}]`
  const innerWidth = 34
  const headerPadding = Math.max(1, innerWidth - 2 - displayWidth(terminalHeaderLeft) - displayWidth(terminalHeaderRight))
  const headerLine = `| ${terminalHeaderLeft}${" ".repeat(headerPadding)}${terminalHeaderRight} |`
  const filterLine = `| ${padDisplayEnd(t("runtime.terminalFilter", { filter: filterLabels[filter] }), innerWidth - 2)} |`

  return (
    <section ref={sectionRef} className="relative z-10 py-24 lg:py-32" id="runtime" aria-labelledby="runtime-h">
      <div className="wrap flex flex-col gap-10">
        <div className="grid grid-cols-12 items-end gap-6">
          <div className="rt-head col-span-12 flex flex-col gap-3 lg:col-span-6">
            <span className="font-mono text-[13px] text-primary">{t("runtime.eyebrow")}</span>
            <h2
              id="runtime-h"
              className="text-[clamp(30px,2vw+20px,50px)] leading-[1.08] font-medium tracking-[-0.03em]"
            >
              {t("runtime.title")}
            </h2>
          </div>
          <div className="rt-head col-span-12 flex flex-col items-start gap-2 lg:col-span-5 lg:col-start-8">
            <p className="text-[17px] leading-relaxed text-foreground/85">{t("runtime.subtitle")}</p>
            <Link className="iron-link" to="/docs/$slug" params={{ slug: "backends" }}>
              <span>{t("runtime.cta")}</span>
              <ArrowRightIcon className="iron-arrow size-4" aria-hidden="true" />
            </Link>
          </div>
        </div>

        <div
          className="rt-window ui frame app-frame grid min-h-[480px] grid-cols-1 overflow-clip rounded-lg border border-input bg-stage/92 shadow-2xl backdrop-blur-md lg:grid-cols-12"
          data-visual=""
          data-ui="window"
          aria-label={t("runtime.windowAriaLabel")}
        >
          <div className="hidden flex-col overflow-clip border-e border-border lg:col-span-4 lg:flex">
            <div className="flex items-center justify-between border-be border-border bg-surface/85 px-4 py-3 font-mono text-[13px] text-muted-foreground">
              <span className="flex items-center gap-1.5" aria-hidden="true">
                <i className="size-2 rounded-full bg-foreground/20" />
                <i className="size-2 rounded-full bg-foreground/20" />
                <i className="size-2 rounded-full bg-foreground/20" />
              </span>
              <span className="truncate">ironside / workspace</span>
              <span>0.4.0</span>
            </div>
            <ul className="m-0 flex flex-1 list-none flex-col gap-0.5 overflow-clip p-2">
              {WORKSPACE_ENTRIES.map((entry) => {
                const active = selectedCrate === entry.id
                return (
                  <li key={entry.id}>
                    <button
                      type="button"
                      onClick={() => setSelectedCrate(entry.id)}
                      className={cn(
                        "flex w-full cursor-pointer items-center justify-between gap-2 rounded-sm border-s-2 px-2.5 py-2 text-start font-mono text-[13px] transition-colors active:scale-[0.99]",
                        active
                          ? "border-primary bg-surface text-foreground"
                          : "border-transparent text-muted-foreground hover:bg-surface/50 hover:text-foreground",
                      )}
                    >
                      <span className="truncate">{entry.path}</span>
                      <Badge variant={active ? "accent" : "secondary"}>{entry.tag}</Badge>
                    </button>
                  </li>
                )
              })}
            </ul>
          </div>

          <div className="flex min-w-0 flex-col lg:col-span-8">
            <Tabs defaultValue="dual" className="flex flex-1 flex-col gap-0">
              <div className="flex flex-wrap items-center justify-between gap-3 border-be border-border bg-surface/85 px-4 py-2.5">
                <span className="font-mono text-[13px] text-foreground">TodoApp · Signal&lt;Vec&lt;TodoItem&gt;&gt;</span>
                <TabsList className="h-9 bg-background">
                  <TabsTrigger value="dual" className="px-3 font-mono text-[13px]">
                    {t("runtime.tabDual")}
                  </TabsTrigger>
                  <TabsTrigger value="rust" className="px-3 font-mono text-[13px]">
                    todo_app/mod.rs
                  </TabsTrigger>
                </TabsList>
              </div>

              <TabsContent value="dual" className="grid flex-1 grid-cols-1 md:grid-cols-2">
                <div className="flex flex-col gap-3 p-5 sm:p-6">
                  <div className="flex items-center justify-between">
                    <span className="font-mono text-[13px] text-muted-foreground">wgpu · cosmic-text</span>
                    <Badge variant="accent">{t("runtime.activeBadge", { count: remaining })}</Badge>
                  </div>

                  <div className="flex items-center gap-2">
                    {(["all", "active", "done"] as const).map((key) => (
                      <button
                        key={key}
                        type="button"
                        onClick={() => setFilter(key)}
                        aria-pressed={filter === key}
                        className={cn(
                          "min-h-9 cursor-pointer rounded-sm border px-3 font-mono text-[13px] transition-colors active:scale-[0.97]",
                          filter === key
                            ? "border-foreground bg-foreground text-background"
                            : "border-border bg-card text-muted-foreground hover:text-foreground",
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
                        onClick={() => toggleTodo(item.id)}
                        className="flex min-h-11 w-full cursor-pointer items-center gap-3 rounded-sm border border-border bg-card px-3 py-2 text-start text-sm text-foreground transition-colors hover:border-input active:scale-[0.99]"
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

                <div className="flex flex-col justify-between gap-3 border-bs border-border bg-code-bg p-5 font-mono text-[13px] sm:p-6 md:border-bs-0 md:border-s">
                  <div className="flex flex-col gap-1.5">
                    <div className="flex items-center justify-between text-muted-foreground">
                      <span>crossterm · CellBuffer</span>
                      <span>80x24</span>
                    </div>
                    <pre className="m-0 overflow-x-auto leading-relaxed text-foreground">
                      <code>
                        {`+${"-".repeat(innerWidth)}+\n`}
                        {`${headerLine}\n`}
                        {`${filterLine}\n`}
                        {`+${"-".repeat(innerWidth)}+\n`}
                        {visible
                          .map((item) => `| [${item.done ? "x" : " "}] ${padDisplayEnd(item.title, innerWidth - 6)} |`)
                          .join("\n")}
                        {`\n+${"-".repeat(innerWidth)}+`}
                      </code>
                    </pre>
                  </div>
                  <p className="text-[13px] text-muted-foreground">{t("runtime.terminalHint")}</p>
                </div>
              </TabsContent>

              <TabsContent value="rust" className="flex flex-1 flex-col bg-code-bg p-6">
                <pre className="m-0 flex-1 overflow-x-auto font-mono text-sm leading-relaxed text-foreground">
                  <code>{SHARED_CODE_SNIPPET}</code>
                </pre>
              </TabsContent>
            </Tabs>

            <div className="flex flex-wrap items-center justify-between gap-2 border-bs border-border bg-surface/70 px-4 py-2.5 font-mono text-[13px] text-muted-foreground">
              <span>$ cargo test --workspace --locked</span>
              <span className="text-foreground">{t("runtime.statusVerified")}</span>
            </div>
          </div>
        </div>
      </div>
    </section>
  )
}

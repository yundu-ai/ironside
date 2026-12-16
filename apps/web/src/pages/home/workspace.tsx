import { useGSAP } from "@gsap/react"
import { ArrowRightIcon, CheckIcon, CopyIcon, TerminalWindowIcon } from "@phosphor-icons/react"
import { Link } from "@tanstack/react-router"
import { cn } from "cn"
import { gsap } from "gsap"
import { ScrollTrigger } from "gsap/ScrollTrigger"
import { useRef, useState } from "react"
import { useTranslation } from "react-i18next"

import { HighlightedCode } from "@/components/site/highlighted-code"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { ShineBorder } from "@/components/ui/shine-border"
import { copyTextToClipboard } from "@/lib/clipboard"

gsap.registerPlugin(useGSAP, ScrollTrigger)

const PLATFORM_ICONS = [
  { name: "Rust", src: "/icons/rust.svg" },
  { name: "Windows", src: "/icons/windows.svg" },
  { name: "Apple", src: "/icons/apple.svg" },
  { name: "Linux", src: "/icons/linux-tux.svg" },
  { name: "Android", src: "/icons/android.svg" },
  { name: "Vulkan", src: "/icons/vulkan.svg" },
] as const

function PlatformRowIcon({ id }: { id: string }) {
  switch (id) {
    case "headless":
      return (
        <img
          src="/icons/mcp.svg"
          alt=""
          aria-hidden="true"
          className="size-4.5 object-contain"
          width={18}
          height={18}
        />
      )
    case "windows":
      return (
        <img
          src="/icons/windows.svg"
          alt=""
          aria-hidden="true"
          className="size-4.5 object-contain"
          width={18}
          height={18}
        />
      )
    case "macos":
      return (
        <img
          src="/icons/apple.svg"
          alt=""
          aria-hidden="true"
          className="size-4.5 object-contain invert opacity-90"
          width={18}
          height={18}
        />
      )
    case "linux":
      return (
        <img
          src="/icons/linux-tux.svg"
          alt=""
          aria-hidden="true"
          className="size-5 object-contain"
          width={20}
          height={20}
        />
      )
    case "android":
      return (
        <img
          src="/icons/android.svg"
          alt=""
          aria-hidden="true"
          className="size-5 object-contain"
          width={20}
          height={20}
        />
      )
    case "ios":
      return (
        <img src="/icons/ios.svg" alt="" aria-hidden="true" className="size-5 object-contain" width={20} height={20} />
      )
    case "harmonyos":
      return (
        <img
          src="/icons/harmonyos.svg"
          alt=""
          aria-hidden="true"
          className="size-5 object-contain"
          width={20}
          height={20}
        />
      )
    case "terminal":
    default:
      return <TerminalWindowIcon size={18} weight="duotone" className="text-primary" aria-hidden="true" />
  }
}

export function WorkspaceIndex() {
  const { t } = useTranslation("home")
  const rootRef = useRef<HTMLElement>(null)
  const [layer, setLayer] = useState(0)
  const [copiedCmd, setCopiedCmd] = useState<string | null>(null)

  const layerFilters = t("crates.layerFilters", { returnObjects: true })
  const crates = t("crates.items", { returnObjects: true })
  const examples = t("platforms.examples", { returnObjects: true })
  const platforms = t("platforms.list", { returnObjects: true })
  const faqItems = t("faq.items", { returnObjects: true })

  useGSAP(
    () => {
      const mm = gsap.matchMedia()
      mm.add("(prefers-reduced-motion: no-preference)", () => {
        gsap.set(".ws-reveal", { y: 26, autoAlpha: 0 })
        ScrollTrigger.batch(".ws-reveal", {
          start: "top 88%",
          once: true,
          onEnter: (batch) => {
            gsap.to(batch, {
              y: 0,
              autoAlpha: 1,
              duration: 0.72,
              stagger: 0.05,
              ease: "power3.out",
              overwrite: true,
            })
          },
        })
      })
      return () => mm.revert()
    },
    { scope: rootRef },
  )

  async function onCopy(cmd: string) {
    const ok = await copyTextToClipboard(cmd)
    if (!ok) return
    setCopiedCmd(cmd)
    window.setTimeout(() => setCopiedCmd((cur) => (cur === cmd ? null : cur)), 1600)
  }

  return (
    <section ref={rootRef} id="workspace" className="relative bg-background py-28 sm:py-36" aria-labelledby="ws-h">
      <div className="wrap flex flex-col gap-28">
        <div className="flex flex-col gap-10">
          <div className="flex flex-col items-start justify-between gap-6 lg:flex-row lg:items-end">
            <div className="flex flex-col gap-3">
              <span className="font-mono text-xs tracking-[0.16em] text-primary">{t("crates.eyebrow")}</span>
              <h2
                id="ws-h"
                className="text-[clamp(36px,4.2vw+14px,74px)] leading-[0.98] font-normal tracking-[-0.04em]"
              >
                {t("crates.title")}
              </h2>
            </div>

            <div className="flex flex-wrap items-center gap-2">
              {layerFilters.map((item) => (
                <button
                  key={item.id}
                  type="button"
                  onClick={() => setLayer(item.id)}
                  className={cn(
                    "min-h-9 cursor-pointer rounded-full border px-4 font-mono text-xs transition-colors",
                    layer === item.id
                      ? "border-foreground bg-foreground text-background"
                      : "border-border bg-transparent text-muted-foreground hover:border-input hover:text-foreground",
                  )}
                >
                  {item.label}
                </button>
              ))}
            </div>
          </div>

          <ul className="m-0 flex list-none flex-col divide-y divide-border border-y border-border p-0">
            {crates.map((crate) => {
              const muted = layer !== 0 && crate.layer !== layer
              return (
                <li
                  key={crate.name}
                  className={cn(
                    "ws-reveal grid grid-cols-12 items-baseline gap-4 py-5 transition-opacity duration-200",
                    muted && "opacity-25",
                  )}
                >
                  <span className="col-span-2 font-mono text-xs text-primary sm:col-span-1">L{crate.layer}</span>
                  <span className="col-span-10 font-mono text-base font-medium text-foreground sm:col-span-4">
                    {crate.name}
                  </span>
                  <span className="col-span-12 text-sm leading-relaxed text-muted-foreground sm:col-span-5">
                    {crate.summary}
                  </span>
                  <span className="col-span-12 flex sm:col-span-2 sm:justify-end">
                    <Badge variant={crate.published ? "accent" : "secondary"}>
                      {crate.published ? t("crates.badgePublished") : t("crates.badgeWorkspace")}
                    </Badge>
                  </span>
                </li>
              )
            })}
          </ul>
        </div>

        <div id="platforms" className="grid grid-cols-12 items-start gap-10">
          <div className="col-span-12 flex flex-col items-start gap-6 lg:col-span-5">
            <span className="font-mono text-xs tracking-[0.16em] text-primary">{t("platforms.eyebrow")}</span>
            <h2 className="text-[clamp(32px,3.2vw+14px,58px)] leading-[1.02] font-normal tracking-[-0.04em]">
              {t("platforms.title")}
            </h2>
            <p className="max-w-[40ch] text-base leading-relaxed text-muted-foreground">{t("platforms.subtitle")}</p>

            <div className="flex flex-wrap items-center gap-2.5">
              {PLATFORM_ICONS.map((icon) => (
                <span key={icon.name} className="flex size-10 items-center justify-center rounded-md bg-[#eef1f4] p-2">
                  <img
                    src={icon.src}
                    alt={icon.name}
                    className="max-h-full max-w-full object-contain"
                    width={22}
                    height={22}
                    loading="lazy"
                  />
                </span>
              ))}
            </div>

            <div className="relative flex w-full flex-col overflow-hidden rounded-xl border border-border bg-stage">
              <ShineBorder duration={14} />
              <div className="flex items-center justify-between border-b border-border px-4 py-2.5 font-mono text-xs text-muted-foreground">
                <span>{t("platforms.runExamplesHeader")}</span>
                <span>v0.4.0 · Apache-2.0</span>
              </div>
              <div className="flex flex-col divide-y divide-border/70">
                {examples.map((item) => {
                  const copied = copiedCmd === item.cmd
                  return (
                    <div key={item.cmd} className="flex items-center justify-between gap-3 px-4 py-3">
                      <div className="flex min-w-0 flex-col gap-0.5">
                        <span className="text-xs text-muted-foreground">{item.label}</span>
                        <HighlightedCode
                          code={item.cmd}
                          lang="bash"
                          className="overflow-x-auto font-mono text-[13px] text-foreground"
                        />
                      </div>
                      <Button
                        type="button"
                        variant="ghost"
                        size="sm"
                        onClick={() => onCopy(item.cmd)}
                        aria-label={t("platforms.copyCommandAria", { label: item.label })}
                      >
                        {copied ? (
                          <>
                            <CheckIcon data-icon="inline-start" aria-hidden="true" />
                            <span>{t("platforms.copied")}</span>
                          </>
                        ) : (
                          <>
                            <CopyIcon data-icon="inline-start" aria-hidden="true" />
                            <span>{t("platforms.copy")}</span>
                          </>
                        )}
                      </Button>
                    </div>
                  )
                })}
              </div>
            </div>
          </div>

          <div className="col-span-12 flex flex-col gap-12 lg:col-span-6 lg:col-start-7">
            <ul className="m-0 flex list-none flex-col divide-y divide-border border-y border-border p-0">
              {platforms.map((plat) => (
                <li
                  key={plat.id}
                  className="ws-reveal flex flex-col gap-1.5 py-4 sm:flex-row sm:items-center sm:justify-between sm:gap-4"
                >
                  <span className="flex min-w-0 items-center gap-3.5">
                    <span className="flex size-9 shrink-0 items-center justify-center rounded-lg border border-border/80 bg-surface/85">
                      <PlatformRowIcon id={plat.id} />
                    </span>
                    <span className="text-lg font-normal text-foreground">{plat.name}</span>
                  </span>
                  <span className="ps-12.5 font-mono text-xs text-muted-foreground sm:shrink-0 sm:ps-0 sm:text-right sm:text-sm">
                    {plat.renderer}
                  </span>
                </li>
              ))}
            </ul>

            <div id="faq" className="flex flex-col divide-y divide-border border-y border-border">
              {faqItems.map((item) => (
                <div key={item.id} className="ws-reveal flex flex-col gap-2 py-5">
                  <h3 className="text-lg font-normal text-foreground">{item.q}</h3>
                  <p className="text-sm leading-relaxed text-muted-foreground">{item.a}</p>
                </div>
              ))}
            </div>

            <Link className="iron-link w-fit" to="/docs/$slug" params={{ slug: "adrs" }}>
              <span>{t("faq.linkAdrs")}</span>
              <ArrowRightIcon className="iron-arrow size-4" aria-hidden="true" />
            </Link>
          </div>
        </div>
      </div>
    </section>
  )
}

import { useGSAP } from "@gsap/react"
import { ArrowRightIcon, CheckIcon, CopyIcon } from "@phosphor-icons/react"
import { Link } from "@tanstack/react-router"
import { gsap } from "gsap"
import { ScrollTrigger } from "gsap/ScrollTrigger"
import { useRef, useState } from "react"
import { useTranslation } from "react-i18next"

import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { copyTextToClipboard } from "@/lib/clipboard"

gsap.registerPlugin(useGSAP, ScrollTrigger)

const PLATFORM_MARKS = [
  { name: "Rust", src: "/icons/rust.svg" },
  { name: "Windows", src: "/icons/windows.svg" },
  { name: "Apple macOS and iOS", src: "/icons/apple.svg" },
  { name: "Linux", src: "/icons/linux-tux.svg" },
  { name: "Android", src: "/icons/android.svg" },
]

export function Platforms() {
  const { t } = useTranslation()
  const sectionRef = useRef<HTMLElement>(null)
  const [copiedCmd, setCopiedCmd] = useState<string | null>(null)

  const examples = t("platforms.examples", { returnObjects: true })
  const platforms = t("platforms.list", { returnObjects: true })

  useGSAP(
    () => {
      const mm = gsap.matchMedia()
      mm.add("(prefers-reduced-motion: no-preference)", () => {
        gsap.set(".plat-row", { x: 24, autoAlpha: 0 })
        ScrollTrigger.batch(".plat-row", {
          start: "top 88%",
          once: true,
          onEnter: (batch) => {
            gsap.to(batch, {
              x: 0,
              autoAlpha: 1,
              duration: 0.65,
              stagger: 0.06,
              ease: "power3.out",
              overwrite: true,
            })
          },
        })
      })
      return () => mm.revert()
    },
    { scope: sectionRef },
  )

  async function copyCommand(cmd: string) {
    const ok = await copyTextToClipboard(cmd)
    if (!ok) {
      setCopiedCmd(null)
      return
    }
    setCopiedCmd(cmd)
    window.setTimeout(() => {
      setCopiedCmd((cur) => (cur === cmd ? null : cur))
    }, 1600)
  }

  return (
    <section
      ref={sectionRef}
      className="relative z-10 border-bs border-border/70 bg-background/88 py-24 backdrop-blur-md lg:py-32"
      id="platforms"
      aria-labelledby="platforms-h"
    >
      <div className="wrap grid grid-cols-12 items-start gap-8 lg:gap-10">
        <div className="col-span-12 flex flex-col items-start gap-6 lg:col-span-5">
          <div className="flex flex-col gap-3">
            <span className="font-mono text-[13px] text-primary">{t("platforms.eyebrow")}</span>
            <h2
              id="platforms-h"
              className="text-[clamp(30px,2.2vw+20px,50px)] leading-[1.08] font-medium tracking-[-0.03em]"
            >
              {t("platforms.title")}
            </h2>
            <p className="max-w-[44ch] text-base leading-relaxed text-muted-foreground">{t("platforms.subtitle")}</p>
          </div>

          <div className="flex flex-wrap items-center gap-2.5">
            {PLATFORM_MARKS.map((mark) => (
              <span
                key={mark.name}
                className="flex size-10 items-center justify-center rounded-sm border border-border/50 bg-icon-plate p-2"
              >
                <img
                  src={mark.src}
                  alt={mark.name}
                  className="max-h-full max-w-full object-contain"
                  width={24}
                  height={24}
                  loading="lazy"
                />
              </span>
            ))}
          </div>

          <div id="quickstart" className="flex w-full flex-col overflow-clip rounded-lg border border-input bg-stage">
            <div className="flex items-center justify-between border-be border-border bg-surface/80 px-4 py-2.5 font-mono text-xs text-muted-foreground">
              <span>{t("platforms.runExamplesHeader")}</span>
              <span>Rust 1.85+</span>
            </div>
            <div className="flex flex-col divide-y divide-border/70">
              {examples.map((ex) => {
                const isCopied = copiedCmd === ex.cmd
                return (
                  <div key={ex.cmd} className="flex items-center justify-between gap-3 px-4 py-3">
                    <div className="flex min-w-0 flex-col gap-0.5">
                      <span className="text-xs text-muted-foreground">{ex.label}</span>
                      <code className="overflow-x-auto font-mono text-[13px] text-foreground">{ex.cmd}</code>
                    </div>
                    <Button
                      type="button"
                      variant="outline"
                      size="sm"
                      onClick={() => copyCommand(ex.cmd)}
                      aria-label={t("platforms.copyCommandAria", { label: ex.label })}
                    >
                      {isCopied ? (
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

          <Link className="iron-link" to="/docs/$slug" params={{ slug: "getting-started" }}>
            <span>{t("platforms.cta")}</span>
            <ArrowRightIcon className="iron-arrow size-4" aria-hidden="true" />
          </Link>
        </div>

        <div className="col-span-12 lg:col-span-6 lg:col-start-7">
          <ul className="m-0 flex list-none flex-col divide-y divide-border border-y border-border p-0">
            {platforms.map((plat) => (
              <li key={plat.name} className="plat-row flex flex-wrap items-center justify-between gap-4 py-5">
                <div className="flex flex-col gap-1">
                  <div className="flex items-center gap-3">
                    <span className="text-lg font-medium text-foreground">{plat.name}</span>
                    <span className="font-mono text-xs text-primary">{plat.host}</span>
                  </div>
                  <span className="font-mono text-sm text-muted-foreground">{plat.renderer}</span>
                </div>
                <Badge variant="outline">{plat.status}</Badge>
              </li>
            ))}
          </ul>
        </div>
      </div>
    </section>
  )
}

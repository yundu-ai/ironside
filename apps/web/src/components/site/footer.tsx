import { useGSAP } from "@gsap/react"
import { ArrowRightIcon } from "@phosphor-icons/react"
import { Link } from "@tanstack/react-router"
import { gsap } from "gsap"
import { ScrollTrigger } from "gsap/ScrollTrigger"
import { useRef } from "react"
import { useTranslation } from "react-i18next"

import { LocaleSwitch, ThemeSwitch } from "@/components/site/controls"
import { Magnetic } from "@/components/site/magnetic"
import { BrandMark } from "@/components/site/nav"
import { Button } from "@/components/ui/button"
import { Separator } from "@/components/ui/separator"
import { sceneState } from "@/pages/home/scene-state"

gsap.registerPlugin(useGSAP, ScrollTrigger)

interface FooterProps {
  animateScene?: boolean
}

export function Footer({ animateScene = false }: FooterProps) {
  const { t } = useTranslation()
  const footerRef = useRef<HTMLElement>(null)

  useGSAP(
    () => {
      if (!animateScene) return
      const mm = gsap.matchMedia()
      mm.add("(prefers-reduced-motion: no-preference)", () => {
        // Reassemble the 3D WebGL titanium monolith in perspective behind the closing CTA
        gsap.to(sceneState, {
          explode: 0.04,
          offsetX: 0.0,
          offsetY: 0.05,
          cellMorph: 0.0,
          focusLayer: -1.0,
          camDist: 3.45,
          camPitch: 0.22,
          camYaw: 3.7,
          dim: 0.22,
          ease: "none",
          scrollTrigger: {
            trigger: footerRef.current,
            start: "top 90%",
            end: "top 25%",
            scrub: 1,
          },
        })

        gsap.from(".close-line", {
          yPercent: 112,
          duration: 0.9,
          stagger: 0.1,
          ease: "power4.out",
          scrollTrigger: {
            trigger: footerRef.current,
            start: "top 75%",
            once: true,
          },
        })
      })
      return () => mm.revert()
    },
    { scope: footerRef, dependencies: [animateScene] },
  )

  return (
    <footer
      ref={footerRef}
      className={
        animateScene
          ? "closing relative z-10 border-bs border-border bg-stage/62 py-24 backdrop-blur-[2px] lg:py-32"
          : "closing relative z-10 border-bs border-border bg-stage py-20 lg:py-24"
      }
      id="contact"
      aria-labelledby="close-h"
    >
      <div className="wrap flex flex-col justify-between gap-20">
        <div className="flex flex-col gap-8">
          <div className="flex flex-col gap-3">
            <span className="font-mono text-[13px] text-primary">{t("footer.eyebrow")}</span>
            <h2
              id="close-h"
              className="text-[clamp(36px,3.6vw+16px,72px)] leading-[1.02] font-medium tracking-[-0.035em]"
            >
              <span className="block overflow-clip pbe-1">
                <span className="close-line block">{t("footer.headlineLine1")}</span>
              </span>
              <span className="block overflow-clip pbe-1">
                <span className="close-line block text-foreground/82">{t("footer.headlineLine2")}</span>
              </span>
            </h2>
            <p className="text-sm text-muted-foreground">{t("footer.versionMeta")}</p>
          </div>
          <Magnetic strength={0.12} className="w-full">
            <Button size="xl" render={<Link to="/docs" />} nativeButton={false}>
              <span>{t("footer.readDocs")}</span>
              <ArrowRightIcon data-icon="inline-end" aria-hidden="true" />
            </Button>
          </Magnetic>
        </div>

        <div className="flex flex-col gap-8">
          <div className="grid grid-cols-2 gap-6 lg:grid-cols-12">
            <div className="col-span-2 flex flex-col gap-3 lg:col-span-4">
              <Link
                className="inline-flex items-center gap-3 text-[clamp(30px,2vw+22px,44px)] leading-none font-medium tracking-tight text-foreground no-underline"
                to="/"
              >
                <BrandMark />
                <span>Ironside</span>
              </Link>
              <p className="text-sm text-muted-foreground">{t("footer.tagline")}</p>
            </div>

            <div className="flex flex-col gap-3 lg:col-span-2">
              <h3 className="text-[13px] font-medium text-muted-foreground">{t("footer.colArchitecture")}</h3>
              <ul className="m-0 flex list-none flex-col gap-2 p-0 text-[15px]">
                <li>
                  <a
                    className="inline-flex min-h-11 items-center text-foreground no-underline hover:text-primary lg:min-h-8"
                    href="/#architecture"
                  >
                    {t("footer.linkPipeline")}
                  </a>
                </li>
                <li>
                  <a
                    className="inline-flex min-h-11 items-center text-foreground no-underline hover:text-primary lg:min-h-8"
                    href="/#runtime"
                  >
                    {t("footer.linkWorkbench")}
                  </a>
                </li>
                <li>
                  <a
                    className="inline-flex min-h-11 items-center text-foreground no-underline hover:text-primary lg:min-h-8"
                    href="/#crates"
                  >
                    {t("footer.linkWorkspace")}
                  </a>
                </li>
                <li>
                  <Link
                    className="inline-flex min-h-11 items-center text-foreground no-underline hover:text-primary lg:min-h-8"
                    to="/docs/$slug"
                    params={{ slug: "architecture" }}
                  >
                    {t("footer.linkLayerRules")}
                  </Link>
                </li>
              </ul>
            </div>

            <div className="flex flex-col gap-3 lg:col-span-2">
              <h3 className="text-[13px] font-medium text-muted-foreground">{t("footer.colBackends")}</h3>
              <ul className="m-0 flex list-none flex-col gap-2 p-0 text-[15px]">
                <li>
                  <a
                    className="inline-flex min-h-11 items-center text-foreground no-underline hover:text-primary lg:min-h-8"
                    href="/#backends"
                  >
                    {t("footer.linkCapabilities")}
                  </a>
                </li>
                <li>
                  <Link
                    className="inline-flex min-h-11 items-center text-foreground no-underline hover:text-primary lg:min-h-8"
                    to="/docs/$slug"
                    params={{ slug: "backends" }}
                  >
                    {t("footer.linkGpuShaders")}
                  </Link>
                </li>
                <li>
                  <Link
                    className="inline-flex min-h-11 items-center text-foreground no-underline hover:text-primary lg:min-h-8"
                    to="/docs/$slug"
                    params={{ slug: "backends" }}
                    hash="native-island"
                  >
                    {t("footer.linkNativeIsland")}
                  </Link>
                </li>
                <li>
                  <Link
                    className="inline-flex min-h-11 items-center text-foreground no-underline hover:text-primary lg:min-h-8"
                    to="/docs/$slug"
                    params={{ slug: "backends" }}
                    hash="terminal-renderer"
                  >
                    {t("footer.linkTerminalCell")}
                  </Link>
                </li>
              </ul>
            </div>

            <div className="flex flex-col gap-3 lg:col-span-2">
              <h3 className="text-[13px] font-medium text-muted-foreground">{t("footer.colDocs")}</h3>
              <ul className="m-0 flex list-none flex-col gap-2 p-0 text-[15px]">
                <li>
                  <Link
                    className="inline-flex min-h-11 items-center text-foreground no-underline hover:text-primary lg:min-h-8"
                    to="/docs"
                  >
                    {t("footer.linkDocsHub")}
                  </Link>
                </li>
                <li>
                  <Link
                    className="inline-flex min-h-11 items-center text-foreground no-underline hover:text-primary lg:min-h-8"
                    to="/docs/$slug"
                    params={{ slug: "getting-started" }}
                  >
                    {t("footer.linkQuickStart")}
                  </Link>
                </li>
                <li>
                  <Link
                    className="inline-flex min-h-11 items-center text-foreground no-underline hover:text-primary lg:min-h-8"
                    to="/docs/$slug"
                    params={{ slug: "adrs" }}
                  >
                    {t("footer.linkAdrArchive")}
                  </Link>
                </li>
                <li>
                  <Link
                    className="inline-flex min-h-11 items-center text-foreground no-underline hover:text-primary lg:min-h-8"
                    to="/docs/$slug"
                    params={{ slug: "glossary" }}
                  >
                    {t("footer.linkGlossary")}
                  </Link>
                </li>
              </ul>
            </div>

            <div className="flex flex-col gap-3 lg:col-span-2">
              <h3 className="text-[13px] font-medium text-muted-foreground">{t("footer.colProject")}</h3>
              <ul className="m-0 flex list-none flex-col gap-2 p-0 text-[15px]">
                <li>
                  <a
                    className="inline-flex min-h-11 items-center text-foreground no-underline hover:text-primary lg:min-h-8"
                    href="/#platforms"
                  >
                    {t("footer.linkPlatforms")}
                  </a>
                </li>
                <li>
                  <a
                    className="inline-flex min-h-11 items-center text-foreground no-underline hover:text-primary lg:min-h-8"
                    href="/#faq"
                  >
                    {t("footer.linkQuestions")}
                  </a>
                </li>
                <li>
                  <a
                    className="inline-flex min-h-11 items-center text-foreground no-underline hover:text-primary lg:min-h-8"
                    href="https://github.com/yundu-ai/ironside"
                    target="_blank"
                    rel="noreferrer"
                  >
                    {t("footer.linkGithubRepo")}
                  </a>
                </li>
                <li>
                  <Link
                    className="inline-flex min-h-11 items-center text-foreground no-underline hover:text-primary lg:min-h-8"
                    to="/docs/$slug"
                    params={{ slug: "release" }}
                  >
                    {t("footer.linkReleaseCli")}
                  </Link>
                </li>
              </ul>
            </div>
          </div>

          <Separator />

          <div className="flex flex-wrap items-center justify-between gap-4 text-[13px] text-muted-foreground">
            <div className="flex flex-wrap items-center gap-x-4 gap-y-1">
              <span>{t("footer.copyright")}</span>
              <span>{t("footer.trademark")}</span>
            </div>
            <div className="flex flex-wrap items-center gap-2">
              <LocaleSwitch />
              <ThemeSwitch />
            </div>
          </div>
        </div>
      </div>
    </footer>
  )
}

import { Link } from "@tanstack/react-router"
import { useTranslation } from "react-i18next"

import { LocaleSwitch } from "@/components/site/controls"
import { BrandMark } from "@/components/site/nav"
import { RollButton } from "@/components/site/roll-button"
import { DiaTextReveal } from "@/components/ui/dia-text-reveal"
import { Separator } from "@/components/ui/separator"

export function Footer() {
  const { t } = useTranslation()

  return (
    <footer
      className="closing relative border-t border-border bg-stage py-24 lg:py-32"
      id="contact"
      aria-labelledby="close-h"
    >
      <div className="wrap flex flex-col justify-between gap-20">
        <div className="flex flex-col gap-8">
          <div className="flex flex-col gap-3">
            <span className="font-mono text-xs tracking-[0.16em] text-primary">{t("footer.eyebrow")}</span>
            <h2
              id="close-h"
              className="text-[clamp(40px,5vw+14px,88px)] leading-[0.96] font-normal tracking-[-0.045em] text-foreground"
            >
              <DiaTextReveal text={t("footer.headlineLine1")} />
            </h2>
            <p className="font-mono text-xs text-muted-foreground">{t("footer.versionMeta")}</p>
          </div>
          <RollButton label={t("footer.readDocs")} to="/docs" variant="xl" />
        </div>

        <div className="flex flex-col gap-8">
          <div className="grid grid-cols-2 gap-6 lg:grid-cols-12">
            <div className="col-span-2 flex flex-col gap-3 lg:col-span-4">
              <Link
                className="inline-flex items-center gap-3 text-3xl leading-none font-normal tracking-[-0.03em] text-foreground no-underline"
                to="/"
              >
                <BrandMark className="size-8" />
                <span>IRONSIDE</span>
              </Link>
              <p className="max-w-[30ch] text-sm text-muted-foreground">{t("footer.tagline")}</p>
            </div>

            <div className="flex flex-col gap-3 lg:col-span-2">
              <h3 className="font-mono text-xs tracking-wider text-muted-foreground uppercase">
                {t("footer.colArchitecture")}
              </h3>
              <ul className="m-0 flex list-none flex-col gap-2 p-0 text-sm">
                <li>
                  <a className="text-foreground/85 no-underline hover:text-primary" href="/#vision">
                    {t("footer.linkVision")}
                  </a>
                </li>
                <li>
                  <a className="text-foreground/85 no-underline hover:text-primary" href="/#spacefarer">
                    {t("footer.linkSpacefarer")}
                  </a>
                </li>
                <li>
                  <a className="text-foreground/85 no-underline hover:text-primary" href="/#workspace">
                    {t("footer.linkWorkspace")}
                  </a>
                </li>
              </ul>
            </div>

            <div className="flex flex-col gap-3 lg:col-span-2">
              <h3 className="font-mono text-xs tracking-wider text-muted-foreground uppercase">
                {t("footer.colBackends")}
              </h3>
              <ul className="m-0 flex list-none flex-col gap-2 p-0 text-sm">
                <li>
                  <Link
                    className="text-foreground/85 no-underline hover:text-primary"
                    to="/docs/$slug"
                    params={{ slug: "backends" }}
                  >
                    {t("footer.linkGpuShaders")}
                  </Link>
                </li>
                <li>
                  <Link
                    className="text-foreground/85 no-underline hover:text-primary"
                    to="/docs/$slug"
                    params={{ slug: "backends" }}
                    hash="native-island"
                  >
                    {t("footer.linkNativeIsland")}
                  </Link>
                </li>
                <li>
                  <Link
                    className="text-foreground/85 no-underline hover:text-primary"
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
              <h3 className="font-mono text-xs tracking-wider text-muted-foreground uppercase">
                {t("footer.colDocs")}
              </h3>
              <ul className="m-0 flex list-none flex-col gap-2 p-0 text-sm">
                <li>
                  <Link className="text-foreground/85 no-underline hover:text-primary" to="/docs">
                    {t("footer.linkDocsHub")}
                  </Link>
                </li>
                <li>
                  <Link
                    className="text-foreground/85 no-underline hover:text-primary"
                    to="/docs/$slug"
                    params={{ slug: "getting-started" }}
                  >
                    {t("footer.linkQuickStart")}
                  </Link>
                </li>
                <li>
                  <Link
                    className="text-foreground/85 no-underline hover:text-primary"
                    to="/docs/$slug"
                    params={{ slug: "adrs" }}
                  >
                    {t("footer.linkAdrArchive")}
                  </Link>
                </li>
              </ul>
            </div>

            <div className="flex flex-col gap-3 lg:col-span-2">
              <h3 className="font-mono text-xs tracking-wider text-muted-foreground uppercase">
                {t("footer.colProject")}
              </h3>
              <ul className="m-0 flex list-none flex-col gap-2 p-0 text-sm">
                <li>
                  <a
                    className="text-foreground/85 no-underline hover:text-primary"
                    href="https://github.com/yundu-ai/ironside"
                    target="_blank"
                    rel="noreferrer"
                  >
                    {t("footer.linkGithubRepo")}
                  </a>
                </li>
                <li>
                  <Link
                    className="text-foreground/85 no-underline hover:text-primary"
                    to="/docs/$slug"
                    params={{ slug: "glossary" }}
                  >
                    {t("footer.linkGlossary")}
                  </Link>
                </li>
                <li>
                  <Link
                    className="text-foreground/85 no-underline hover:text-primary"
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

          <div className="flex flex-wrap items-center justify-between gap-4 font-mono text-xs text-muted-foreground">
            <span>{t("footer.copyright")}</span>
            <div className="flex flex-wrap items-center gap-4">
              <span>{t("footer.trademark")}</span>
              <LocaleSwitch />
            </div>
          </div>
        </div>
      </div>
    </footer>
  )
}

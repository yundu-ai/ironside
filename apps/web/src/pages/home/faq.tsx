import { useGSAP } from "@gsap/react"
import { ArrowRightIcon } from "@phosphor-icons/react"
import { Link } from "@tanstack/react-router"
import { gsap } from "gsap"
import { ScrollTrigger } from "gsap/ScrollTrigger"
import { useRef } from "react"
import { useTranslation } from "react-i18next"

gsap.registerPlugin(useGSAP, ScrollTrigger)

export function FaqSection() {
  const { t } = useTranslation()
  const sectionRef = useRef<HTMLElement>(null)
  const faqItems = t("faq.items", { returnObjects: true })

  useGSAP(
    () => {
      const mm = gsap.matchMedia()
      mm.add("(prefers-reduced-motion: no-preference)", () => {
        gsap.set(".faq-row", { y: 24, autoAlpha: 0 })
        ScrollTrigger.batch(".faq-row", {
          start: "top 88%",
          once: true,
          onEnter: (batch) => {
            gsap.to(batch, {
              y: 0,
              autoAlpha: 1,
              duration: 0.65,
              stagger: 0.08,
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

  return (
    <section
      ref={sectionRef}
      className="relative z-10 border-bs border-border/70 bg-stage/84 py-24 backdrop-blur-md lg:py-32"
      id="faq"
      aria-labelledby="faq-h"
    >
      <div className="wrap grid grid-cols-12 items-start gap-8 lg:gap-10">
        <div className="col-span-12 flex flex-col items-start gap-4 lg:col-span-5">
          <span className="font-mono text-[13px] text-primary">{t("faq.eyebrow")}</span>
          <h2
            id="faq-h"
            className="text-[clamp(30px,2.2vw+20px,50px)] leading-[1.08] font-medium tracking-[-0.03em]"
          >
            {t("faq.title")}
          </h2>
          <p className="max-w-[40ch] text-base leading-relaxed text-muted-foreground">{t("faq.subtitle")}</p>
          <div className="flex flex-col items-start gap-1">
            <Link className="iron-link" to="/docs/$slug" params={{ slug: "adrs" }}>
              <span>{t("faq.linkAdrs")}</span>
              <ArrowRightIcon className="iron-arrow size-4" aria-hidden="true" />
            </Link>
            <Link className="iron-link" to="/docs/$slug" params={{ slug: "release" }}>
              <span>{t("faq.linkRelease")}</span>
              <ArrowRightIcon className="iron-arrow size-4" aria-hidden="true" />
            </Link>
          </div>
        </div>

        <div className="col-span-12 lg:col-span-6 lg:col-start-7">
          <div className="faq flex flex-col divide-y divide-border border-y border-border">
            {faqItems.map((item) => (
              <div key={item.q} className="faq-row flex flex-col gap-2 py-6">
                <h3 className="text-[19px] leading-snug font-medium text-foreground">{item.q}</h3>
                <p className="max-w-[60ch] text-base leading-relaxed text-foreground/85">{item.a}</p>
              </div>
            ))}
          </div>
        </div>
      </div>
    </section>
  )
}

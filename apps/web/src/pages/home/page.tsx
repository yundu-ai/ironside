import { useEffect } from "react"
import { useTranslation } from "react-i18next"

import { Footer } from "@/components/site/footer"
import { Nav } from "@/components/site/nav"

import { ArchitectureChaptersSection } from "./architecture"
import { BackendsGridSection } from "./bakends"
import { WorkspaceCratesSection } from "./crates"
import { FaqSection } from "./faq"
import { Hero } from "./hero"
import { KineticMarquee } from "./marquee"
import { Platforms } from "./platforms"
import { RuntimeAppFrameSection } from "./runtime"
import { SceneBackdrop } from "./scene-backdrop"

export function HomePage() {
  const { t } = useTranslation()
  const title = t("meta.homeTitle")

  useEffect(() => {
    document.title = title
  }, [title])

  return (
    <>
      <SceneBackdrop />
      <Nav currentPage="home" />
      <main id="top" className="relative z-10">
        <Hero />
        <KineticMarquee />
        <ArchitectureChaptersSection />
        <RuntimeAppFrameSection />
        <BackendsGridSection />
        <WorkspaceCratesSection />
        <Platforms />
        <FaqSection />
      </main>
      <Footer animateScene />
    </>
  )
}

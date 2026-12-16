import { useEffect } from "react"
import { useTranslation } from "react-i18next"

import { SmoothCursor } from "@/components/site/cursor"
import { Footer } from "@/components/site/footer"
import { Nav } from "@/components/site/nav"

import { Hero } from "./hero"
import { RuntimeAppFrameSection } from "./runtime"
import { Showcase } from "./showcase"
import { SpacefarerSection } from "./spacefarer"
import { Vision } from "./vision"
import { WorkspaceIndex } from "./workspace"

export function HomePage() {
  const { t } = useTranslation("home")
  const pageTitle = t("meta.homeTitle")

  useEffect(() => {
    document.title = pageTitle
  }, [pageTitle])

  return (
    <>
      <SmoothCursor />
      <Nav currentPage="home" />
      <main id="top">
        <Hero />
        <Vision />
        <Showcase />
        <RuntimeAppFrameSection />
        <SpacefarerSection />
        <WorkspaceIndex />
      </main>
      <Footer />
    </>
  )
}

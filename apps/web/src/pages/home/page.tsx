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

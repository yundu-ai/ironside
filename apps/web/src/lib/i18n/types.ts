import type { en } from "./en"

export type TranslationSchema = {
  meta: Record<keyof typeof en.meta, string>
  controls: Record<keyof typeof en.controls, string>
  nav: {
    skipToContent: string
    mainLabel: string
    vision: string
    subsystems: string
    spacefarer: string
    architecture: string
    architectureSubmenu: string
    backends: string
    crates: string
    platforms: string
    docs: string
    documentation: string
    github: string
    readDocs: string
    openMenu: string
    closeMenu: string
    mega: Record<keyof typeof en.nav.mega, string>
  }
  footer: Record<keyof typeof en.footer, string>
  hero: Record<keyof typeof en.hero, string>
  vision: Record<keyof typeof en.vision, string>
  showcase: {
    title: string
    subtitle: string
    islandSvgTitle: string
    islandSvgSub: string
    terminalFlush: string
    items: ReadonlyArray<{
      id: string
      meta: string
      title: string
      slug: string
      kind: "gpu" | "island" | "terminal" | "rust"
      staggerRight: boolean
    }>
  }
  spacefarer: Record<keyof typeof en.spacefarer, string>
  marquee: Record<keyof typeof en.marquee, string>
  architecture: {
    eyebrow: string
    title: string
    subtitle: string
    cta: string
    activeLayerPrefix: string
    layers: ReadonlyArray<{
      index: number
      code: string
      crateName: string
      title: string
      body: string
      tag: string
    }>
  }
  runtime: {
    eyebrow: string
    title: string
    subtitle: string
    cta: string
    windowAriaLabel: string
    tabDual: string
    activeBadge: string
    filters: { all: string; active: string; done: string }
    initialTodos: ReadonlyArray<{ id: number; title: string; done: boolean }>
    terminalTitle: string
    terminalActive: string
    terminalFilter: string
    terminalHint: string
    terminalFooter: string
    statusVerified: string
  }
  backends: {
    eyebrow: string
    titleMain: string
    titleMuted: string
    card1Title: string
    card1Desc: string
    pauseDiagram: string
    resumeDiagram: string
    diagramAriaLabel: string
    shaderPipeline: ReadonlyArray<{ stage: string; spec: string; badge: string }>
    card2Title: string
    card2Desc: string
    card3Title: string
    card3Desc: string
    hostCapabilities: string
    capabilitiesEnabled: string
    capabilityToggles: ReadonlyArray<{ id: string; label: string; detail: string; initial: boolean }>
    card4Title: string
    card4Desc: string
    gatesBadge: string
    releaseGates: ReadonlyArray<{ step: string; cmd: string; icon: string; status: string }>
  }
  crates: {
    eyebrow: string
    title: string
    subtitle: string
    cta: string
    depsPrefix: string
    badgePublished: string
    badgeWorkspace: string
    layerFilters: ReadonlyArray<{ id: number; label: string }>
    items: ReadonlyArray<{
      name: string
      layer: number
      layerLabel: string
      summary: string
      deps: string
      published: boolean
    }>
    proofCounts: ReadonlyArray<{ value: number; label: string }>
  }
  platforms: {
    eyebrow: string
    title: string
    subtitle: string
    runExamplesHeader: string
    copy: string
    copied: string
    copyCommandAria: string
    cta: string
    examples: ReadonlyArray<{ label: string; cmd: string }>
    list: ReadonlyArray<{ id: string; name: string; host: string; renderer: string; status: string }>
  }
  faq: {
    eyebrow: string
    title: string
    subtitle: string
    linkAdrs: string
    linkRelease: string
    items: ReadonlyArray<{ id: string; q: string; a: string }>
  }
  scene: Record<keyof typeof en.scene, string>
  docs: {
    badgeVersion: string
    badgeToolchain: string
    title: string
    summary: string
    searchLabel: string
    searchPlaceholder: string
    fastestStart: string
    copy: string
    copied: string
    copyAria: string
    allGroups: string
    groups: {
      "getting-started": string
      "core-architecture": string
      "rendering-host": string
      reference: string
    }
    emptyTitle: string
    emptyDescription: string
    resetFilter: string
    sectionsCount: string
    notFoundHeading: string
    notFoundPrefix: string
    notFoundSuffix: string
    returnToHub: string
    sidebarAria: string
    allDocumentation: string
    adjacentAria: string
    previous: string
    next: string
    onThisPage: string
  }
}

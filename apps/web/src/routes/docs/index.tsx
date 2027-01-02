import { createFileRoute } from "@tanstack/react-router"

import { DocsHubPage } from "@/pages/docs/page"

export const Route = createFileRoute("/docs/")({
  head: () => ({
    meta: [
      { title: "Documentation — Ironside Agent-First Rust Framework" },
      {
        name: "description",
        content:
          "Agent Kernel, Semantic Tree, MCP 2026-07-28 protocol adapters, 22-crate five-layer workspace reference (19 publishable crates), GPU/Software/PDF/Embedded/Terminal backends, glossary and ADRs for Ironside v0.6.0.",
      },
    ],
  }),
  component: DocsHubPage,
})

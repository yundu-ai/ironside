import { createFileRoute } from "@tanstack/react-router"

import { DocsHubPage } from "@/pages/docs/page"

export const Route = createFileRoute("/docs/")({
  head: () => ({
    meta: [
      { title: "Documentation — Ironside Agent-First Rust Framework" },
      {
        name: "description",
        content:
          "Agent Kernel, Semantic Tree, protocol adapters, 11-crate five-layer workspace reference, GPU and Terminal backends, glossary and ADR-001 to ADR-014 for Ironside v0.4.0.",
      },
    ],
  }),
  component: DocsHubPage,
})

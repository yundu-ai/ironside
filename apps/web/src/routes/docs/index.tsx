import { createFileRoute } from "@tanstack/react-router"

import { DocsHubPage } from "@/pages/docs/page"

export const Route = createFileRoute("/docs/")({
  head: () => ({
    meta: [
      { title: "Documentation — Ironside Rust UI Framework" },
      {
        name: "description",
        content:
          "Guides, five-layer workspace reference, GPU and Terminal rendering backends, shader architecture, glossary and ADRs for Ironside v0.3.1.",
      },
    ],
  }),
  component: DocsHubPage,
})

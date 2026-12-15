import { createFileRoute } from "@tanstack/react-router"

import { getDocBySlug } from "@/pages/docs/catalog"
import { Reader } from "@/pages/docs/reader"

export const Route = createFileRoute("/docs/$slug")({
  head: ({ params }) => {
    const page = getDocBySlug(params.slug)
    return {
      meta: [
        {
          title: page ? `${page.title} — Ironside Docs` : "Page Not Found — Ironside Docs",
        },
        {
          name: "description",
          content: page?.summary ?? "Ironside Rust UI framework documentation.",
        },
      ],
    }
  },
  component: DocSlugRoute,
})

function DocSlugRoute() {
  const { slug } = Route.useParams()
  return <Reader slug={slug} />
}

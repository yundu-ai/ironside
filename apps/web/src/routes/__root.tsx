import { createRootRoute, HeadContent, Outlet, Scripts } from "@tanstack/react-router"

import appCss from "@/styles/app.css?url"

export const Route = createRootRoute({
  head: () => ({
    meta: [
      { charSet: "utf-8" },
      { name: "viewport", content: "width=device-width, initial-scale=1, viewport-fit=cover" },
      { title: "Ironside — Rust-First Cross-Platform UI Framework" },
      {
        name: "description",
        content:
          "Build native Rust applications across seven platforms with wgpu, Native View Islands and first-class crossterm terminal rendering.",
      },
      { name: "site-kind", content: "software" },
      { name: "page-type", content: "software" },
      { name: "theme-color", content: "#07080b" },
      { property: "og:type", content: "website" },
      { property: "og:title", content: "Ironside — Rust-First Cross-Platform UI Framework" },
      {
        property: "og:description",
        content:
          "Build native Rust applications across seven platforms with wgpu, Native View Islands and first-class crossterm terminal rendering.",
      },
      { property: "og:image", content: "/share.jpg" },
      { name: "twitter:card", content: "summary_large_image" },
    ],
    links: [
      { rel: "icon", href: "/favicon.svg", type: "image/svg+xml" },
      { rel: "preconnect", href: "https://fonts.googleapis.com" },
      { rel: "preconnect", href: "https://fonts.gstatic.com", crossOrigin: "anonymous" },
      {
        rel: "stylesheet",
        href: "https://fonts.googleapis.com/css2?family=DM+Sans:ital,opsz,wght@0,9..40,300..600;1,9..40,400&family=IBM+Plex+Mono:wght@400;500&display=swap",
      },
      { rel: "stylesheet", href: appCss },
    ],
  }),
  component: RootDocument,
})

function RootDocument() {
  return (
    <html lang="en" data-type="software" data-radius="sharp" data-buttons="solid">
      <head>
        <HeadContent />
      </head>
      <body>
        <Outlet />
        <Scripts />
      </body>
    </html>
  )
}

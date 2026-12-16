import { createRootRoute, HeadContent, Outlet, Scripts } from "@tanstack/react-router"
import { useEffect } from "react"
import { I18nextProvider } from "react-i18next"

import { i18next } from "@/lib/i18n"
import {
  PREFERENCES_STORAGE_KEY,
  readSystemPrefersDark,
  THEME_COLOR_DARK,
  THEME_COLOR_LIGHT,
  usePreferencesStore,
} from "@/stores/preferences"

import appCss from "@/styles/app.css?url"

const PRE_PAINT_BOOTSTRAP_SCRIPT = `(() => {
  var r = document.documentElement;
  r.classList.add('m-enter');
  setTimeout(function () { r.classList.add('m-enter-done'); }, 700);
  try {
    var raw = localStorage.getItem('${PREFERENCES_STORAGE_KEY}');
    if (!raw) return;
    var parsed = JSON.parse(raw);
    var st = parsed && parsed.state;
    if (!st) return;
    if (st.theme === 'light' || st.theme === 'dark') {
      r.setAttribute('data-theme', st.theme);
      var meta = document.querySelector('meta[name="theme-color"][data-dynamic-theme]');
      if (meta) meta.setAttribute('content', st.theme === 'dark' ? '${THEME_COLOR_DARK}' : '${THEME_COLOR_LIGHT}');
    }
    if (st.locale === 'zh-CN' || st.locale === 'en') {
      r.setAttribute('lang', st.locale);
    }
  } catch (_) {}
})();`

export const Route = createRootRoute({
  head: () => ({
    meta: [
      { charSet: "utf-8" },
      { name: "viewport", content: "width=device-width, initial-scale=1, viewport-fit=cover" },
      { name: "color-scheme", content: "light dark" },
      { title: "Ironside: Agent-First Rust framework for headless, desktop, mobile and terminal" },
      {
        name: "description",
        content:
          "Agent-First Rust cross-platform framework with headless Agent Kernel, Semantic Tree, MCP/CLI protocol adapters, wgpu surfaces, Native View Islands and crossterm terminal rendering.",
      },
      { name: "site-kind", content: "software" },
      { name: "page-type", content: "software" },
      { name: "theme-color", content: THEME_COLOR_DARK, "data-dynamic-theme": "" } as Record<string, string>,
      { property: "og:type", content: "website" },
      { property: "og:title", content: "Ironside: Agent-First Rust framework for headless, desktop, mobile and terminal" },
      {
        property: "og:description",
        content:
          "Agent-First Rust cross-platform framework with headless Agent Kernel, Semantic Tree, MCP/CLI protocol adapters, wgpu surfaces, Native View Islands and crossterm terminal rendering.",
      },
      { property: "og:image", content: "/share.jpg" },
      { name: "twitter:card", content: "summary_large_image" },
    ],
    links: [
      { rel: "icon", href: "/favicon.svg", type: "image/svg+xml" },
      { rel: "icon", href: "/favicon.ico", sizes: "any" },
      { rel: "apple-touch-icon", href: "/apple-touch-icon.png" },
      { rel: "manifest", href: "/site.webmanifest" },
      { rel: "preconnect", href: "https://fonts.googleapis.com" },
      { rel: "preconnect", href: "https://fonts.gstatic.com", crossOrigin: "anonymous" },
      {
        rel: "stylesheet",
        href: "https://fonts.googleapis.com/css2?family=IBM+Plex+Mono:wght@400;500&family=IBM+Plex+Sans:wght@400;500;600&display=swap",
      },
      { rel: "stylesheet", href: appCss },
    ],
    scripts: [
      {
        children: PRE_PAINT_BOOTSTRAP_SCRIPT,
      },
    ],
  }),
  component: RootDocument,
})

function PreferencesSync() {
  useEffect(() => {
    void Promise.resolve(usePreferencesStore.persist.rehydrate()).then(() => {
      usePreferencesStore.getState().setSystemDark(readSystemPrefersDark())
    })

    const mq = window.matchMedia("(prefers-color-scheme: dark)")
    function onSchemeChange(event: MediaQueryListEvent) {
      usePreferencesStore.getState().setSystemDark(event.matches)
    }

    function onStorage(event: StorageEvent) {
      if (event.key === null || event.key === PREFERENCES_STORAGE_KEY) {
        void usePreferencesStore.persist.rehydrate()
      }
    }

    mq.addEventListener("change", onSchemeChange)
    window.addEventListener("storage", onStorage)
    return () => {
      mq.removeEventListener("change", onSchemeChange)
      window.removeEventListener("storage", onStorage)
    }
  }, [])

  return null
}

function RootDocument() {
  return (
    <html lang="en" data-type="software" data-radius="sharp" data-buttons="solid" suppressHydrationWarning>
      <head>
        <HeadContent />
      </head>
      <body>
        <I18nextProvider i18n={i18next}>
          <PreferencesSync />
          <Outlet />
        </I18nextProvider>
        <Scripts />
      </body>
    </html>
  )
}

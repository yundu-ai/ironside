import { bindings, defineConfig } from "cf/config"

const LOCAL_SITE_URL = "http://localhost:3000"
const GITHUB_REPO_SLUG = "yundu-ai/ironside"

export default defineConfig(({ mode }) => {
  const isProd = mode === "production"

  return {
    worker: {
      name: "ironside-web",
      entrypoint: "@tanstack/react-start/server-entry",
      compatibilityDate: "2026-12-08",
      compatibilityFlags: ["nodejs_compat"],
      observability: {
        enabled: true,
        logs: {
          enabled: true,
          headSamplingRate: 1,
        },
        traces: {
          enabled: true,
          headSamplingRate: 0.05,
        },
      },
      env: {
        SITE_URL: bindings.text(process.env.SITE_URL ?? (isProd ? "https://ironside.dev" : LOCAL_SITE_URL)),
        GITHUB_REPO: bindings.text(process.env.GITHUB_REPO ?? GITHUB_REPO_SLUG),
      },
    },
  }
})

import { bindings, defineConfig } from "cf/config"

const LOCAL_SITE_URL = "http://localhost:3000"
const PROD_DOMAIN = "ironside.yunduapi.dev"
const PROD_SITE_URL = `https://${PROD_DOMAIN}`
const GITHUB_REPO_SLUG = "yundu-ai/ironside"

export default defineConfig(({ mode }) => {
  const isProd = mode === "production"

  return {
    worker: {
      name: "ironside-web",
      entrypoint: "@tanstack/react-start/server-entry",
      compatibilityDate: "2026-12-08",
      compatibilityFlags: ["nodejs_compat"],
      domains: [PROD_DOMAIN],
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
        SITE_URL: bindings.text(process.env.SITE_URL ?? (isProd ? PROD_SITE_URL : LOCAL_SITE_URL)),
        GITHUB_REPO: bindings.text(process.env.GITHUB_REPO ?? GITHUB_REPO_SLUG),
      },
    },
  }
})

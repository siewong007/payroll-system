/// <reference types="vitest" />
import { defineConfig } from 'vitest/config'
import { loadEnv, type Plugin } from 'vite'
import react from '@vitejs/plugin-react'
import tailwindcss from '@tailwindcss/vite'
import { execSync } from 'node:child_process'
import fs from 'node:fs'
import path from 'node:path'

interface AppVersionMeta {
  version: string
  revision: string
  buildId: string
  builtAt: string
}

function resolveAppVersionMeta(command: string): AppVersionMeta {
  const pkgPath = path.resolve(import.meta.dirname, './package.json')
  const pkg = JSON.parse(fs.readFileSync(pkgPath, 'utf8')) as { version?: string }
  const version = pkg.version?.trim() || '0.0.0'

  let revision =
    process.env.APP_BUILD_SHA?.trim() ||
    process.env.VITE_APP_REVISION?.trim() ||
    process.env.GITHUB_SHA?.trim() ||
    ''

  if (!revision) {
    try {
      revision = execSync('git rev-parse HEAD', {
        cwd: import.meta.dirname,
        stdio: ['ignore', 'pipe', 'ignore'],
      })
        .toString('utf8')
        .trim()
    } catch {
      revision = 'dev'
    }
  }
  if (!revision) {
    revision = 'dev'
  }

  const builtAt = new Date().toISOString()
  const buildId =
    revision !== 'dev'
      ? `${version}+${revision.slice(0, 7)}`
      : command === 'build'
        ? `${version}+build-${builtAt}`
        : `${version}+dev`

  return { version, revision, buildId, builtAt }
}

function appVersionManifestPlugin(meta: AppVersionMeta): Plugin {
  const manifestBody = `${JSON.stringify(meta, null, 2)}\n`
  let isBuild = false
  let outDir = path.resolve(import.meta.dirname, './dist')

  return {
    name: 'app-version-manifest',
    configResolved(config) {
      isBuild = config.command === 'build'
      outDir = path.resolve(config.root, config.build.outDir)
    },
    configureServer(server) {
      server.middlewares.use((req, res, next) => {
        const pathname = (req.url ?? '').split('?')[0]
        if (pathname !== '/version.json') {
          next()
          return
        }
        res.statusCode = 200
        res.setHeader('Content-Type', 'application/json; charset=utf-8')
        res.setHeader('Cache-Control', 'no-store')
        res.end(manifestBody)
      })
    },
    generateBundle() {
      this.emitFile({
        type: 'asset',
        fileName: 'version.json',
        source: manifestBody,
      })
    },
    closeBundle() {
      if (!isBuild) return
      const swPath = path.join(outDir, 'sw.js')
      if (!fs.existsSync(swPath)) {
        throw new Error(`Expected built service worker at ${swPath} to stamp SW_BUILD_ID`)
      }
      const marker = "const SW_BUILD_ID = 'dev';"
      const swSource = fs.readFileSync(swPath, 'utf8')
      if (!swSource.includes(marker)) {
        throw new Error(`Service worker at ${swPath} is missing marker "${marker}"`)
      }
      const stamped = swSource.replace(
        marker,
        `const SW_BUILD_ID = ${JSON.stringify(meta.buildId)};`,
      )
      fs.writeFileSync(swPath, stamped, 'utf8')
    },
  }
}

function cspConnectSrcPlugin(mode: string) {
  const env = loadEnv(mode, import.meta.dirname, 'VITE_')
  let apiOrigin = 'https://api.payrollmy.com'
  if (env.VITE_API_URL) {
    try {
      const parsed = new URL(env.VITE_API_URL)
      if (parsed.protocol === 'https:' || parsed.protocol === 'http:') {
        apiOrigin = parsed.origin
      }
    } catch {
      // Relative VITE_API_URL uses 'self'.
    }
  }
  return {
    name: 'csp-connect-src',
    transformIndexHtml(html: string, ctx?: { server?: unknown }) {
      const devSources = ctx?.server
        ? ' http://localhost:* ws://localhost:* http://127.0.0.1:* ws://127.0.0.1:*'
        : ''
      const connectSrc = `connect-src 'self'${devSources} ${apiOrigin} https://challenges.cloudflare.com https://cloudflareinsights.com;`
      return html.replace(/connect-src\s+[^;]+;/, connectSrc)
    },
  }
}

function assertSafeBuildApiUrl(mode: string, command: string) {
  if (command !== 'build') return
  const env = loadEnv(mode, import.meta.dirname, 'VITE_')
  const raw = env.VITE_API_URL?.trim()
  if (!raw || raw.startsWith('/')) return
  let parsed: URL
  try {
    parsed = new URL(raw)
  } catch {
    throw new Error(`Invalid VITE_API_URL for production build: ${raw}`)
  }
  const isLocalHost = parsed.hostname === 'localhost' || parsed.hostname === '127.0.0.1'
  if (parsed.protocol !== 'https:' && !isLocalHost) {
    throw new Error(`Production builds require HTTPS for VITE_API_URL (got ${parsed.origin})`)
  }
}

export default defineConfig(({ mode, command }) => {
  assertSafeBuildApiUrl(mode, command)
  const appVersionMeta = resolveAppVersionMeta(command)
  const apiProxyTarget = process.env.VITE_DEV_API_PROXY_TARGET || 'http://localhost:8080'
  return {
  plugins: [react(), tailwindcss(), cspConnectSrcPlugin(mode), appVersionManifestPlugin(appVersionMeta)],
  define: {
    __APP_VERSION__: JSON.stringify(appVersionMeta.version),
    __APP_REVISION__: JSON.stringify(appVersionMeta.revision),
    __APP_BUILD_ID__: JSON.stringify(appVersionMeta.buildId),
    __APP_BUILT_AT__: JSON.stringify(appVersionMeta.builtAt),
    ...(process.env.E2E_DISABLE_TURNSTILE === '1'
      ? { 'import.meta.env.VITE_TURNSTILE_SITE_KEY': JSON.stringify('') }
      : {}),
  },
  resolve: {
    alias: {
      '@': path.resolve(import.meta.dirname, './src'),
    },
  },
  worker: {
    format: 'es',
  },
  build: {
    rolldownOptions: {
      output: {
        codeSplitting: {
          groups: [
            { name: 'locale-en', test: /[\\/]src[\\/]i18n[\\/]locales[\\/]en([\\/]|$)/, priority: 40 },
            { name: 'locale-ms', test: /[\\/]src[\\/]i18n[\\/]locales[\\/]ms([\\/]|$)/, priority: 40 },
            { name: 'locale-zh-cn', test: /[\\/]src[\\/]i18n[\\/]locales[\\/]zh-CN([\\/]|$)/, priority: 40 },
            { name: 'locale-zh-tw', test: /[\\/]src[\\/]i18n[\\/]locales[\\/]zh-TW([\\/]|$)/, priority: 40 },
            { name: 'server-error-map', test: /[\\/]src[\\/]i18n[\\/]serverErrorMap/, priority: 40 },
            {
              name: 'vendor-react',
              test: /[\\/]node_modules[\\/](react|react-dom|react-router|scheduler)[\\/]/,
              priority: 30,
            },
            {
              name: 'vendor-i18n',
              test: /[\\/]node_modules[\\/](i18next|react-i18next|i18next-browser-languagedetector)[\\/]/,
              priority: 25,
            },
            { name: 'vendor-tanstack', test: /[\\/]node_modules[\\/]@tanstack[\\/]/, priority: 25 },
            { name: 'vendor-http', test: /[\\/]node_modules[\\/]axios[\\/]/, priority: 25 },
            { name: 'vendor-icons', test: /[\\/]node_modules[\\/]lucide-react[\\/]/, priority: 20 },
            { name: 'vendor-qr', test: /[\\/]node_modules[\\/]qrcode[\\/]/, priority: 20 },
            {
              name: 'app-shared',
              test: /[\\/]src[\\/](api|components[\\/]ui|hooks|lib)[\\/]/,
              minShareCount: 2,
              priority: 10,
            },
          ],
        },
      },
    },
  },
  server: {
    host: '127.0.0.1',
    port: 5173,
    proxy: {
      '/api': {
        target: apiProxyTarget,
        changeOrigin: true,
      },
    },
  },
  preview: {
    proxy: {
      '/api': {
        target: apiProxyTarget,
        changeOrigin: true,
      },
    },
  },
  test: {
    environment: 'jsdom',
    globals: true,
    setupFiles: './src/tests/setup.ts',
    exclude: ['**/node_modules/**', '**/dist/**', 'e2e/**', 'playwright-report/**', 'test-results/**'],
    testTimeout: 15_000,
    coverage: {
      provider: 'v8',
      reporter: ['text', 'lcov'],
      include: ['src/**/*.{ts,tsx}'],
      exclude: ['src/tests/**', 'src/types/**'],
    },
  },
  }
})

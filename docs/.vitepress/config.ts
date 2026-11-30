// 文档配置不引入 @types/node；node:url 由运行时提供
// @ts-expect-error TS2591
import { createReadStream, existsSync } from 'node:fs'
// @ts-expect-error TS2591
import { join } from 'node:path'
// @ts-expect-error TS2591
import { fileURLToPath } from 'node:url'

import { defineConfig, type HeadConfig } from 'vitepress'

import { createLangRedirectScript } from './theme/lang-redirect.js'

const repoRoot = fileURLToPath(new URL('../..', import.meta.url))

/** 正式站点。sitemap、canonical、Open Graph 都用这个绝对地址 */
const siteOrigin = 'https://www.hepengju.com'

const descriptionEn =
  'Open-source, lightweight Redis desktop client for Windows, macOS, and Linux, built with Tauri. Standalone, cluster, and sentinel. Strings, JSON, search, time series, and vectors, plus a workbench, config diff, memory analysis, slowlog, monitor, and charts.'

const descriptionZh =
  '开源轻量的跨平台 Redis 桌面客户端，基于 Tauri，支持 Windows、macOS、Linux。可连单机、集群和哨兵。键值涵盖字符串、JSON、搜索、时序和向量，并提供工作台、配置比对、内存分析、慢日志、监控与图表。'

/** 子路径部署时改为 `/仓库名/`（建议以 / 结尾），与 Vite `base` 一致 */
const siteBase: string = '/'

const viteBase = siteBase === '/' ? '/' : siteBase.endsWith('/') ? siteBase : `${siteBase}/`

type TxtResponse = { setHeader: (name: string, value: string) => void }

/** 中文 Windows 把不带 charset 的 text/plain 按 GBK 解码。public 里的 txt 一律按 UTF-8 返回 */
function plainTextUtf8() {
  function handler(dir: string) {
    return (req: { url?: string }, res: TxtResponse, next: () => void) => {
      const url = (req.url ?? '').split('?')[0]
      if (!url.endsWith('.txt') || url.includes('..')) return next()
      const file = join(dir, url.slice(1))
      if (!existsSync(file)) return next()
      res.setHeader('Content-Type', 'text/plain; charset=utf-8')
      createReadStream(file).pipe(res)
    }
  }
  return {
    name: 'plain-text-utf8',
    configureServer(server: {
      middlewares: { use: (fn: ReturnType<typeof handler>) => void }
      config: { publicDir: string }
    }) {
      server.middlewares.use(handler(server.config.publicDir))
    },
    configurePreviewServer(server: {
      middlewares: { use: (fn: ReturnType<typeof handler>) => void }
      config: { build: { outDir: string } }
    }) {
      server.middlewares.use(handler(server.config.build.outDir))
    },
  }
}

function siteAsset(path: string) {
  const p = path.replace(/^\//, '')
  if (viteBase === '/') return `/${p}`
  const b = viteBase.replace(/\/$/, '')
  return `${b}/${p}`
}

// https://vitepress.dev/reference/site-config
export default defineConfig({
  base: viteBase,
  title: 'RedisME',
  description: descriptionEn,
  // cleanUrls 关闭时，路径规则与 VitePress sitemap 一致：index.md → 目录，其余保留 .html
  sitemap: { hostname: siteOrigin },
  head: [
    ['link', { rel: 'icon', type: 'image/svg+xml', href: siteAsset('images/logo.svg') }],
    ['link', { rel: 'icon', type: 'image/png', href: siteAsset('images/logo.png') }],
    // 根路径：中文浏览器或已选中文 → /zh/（见 theme/lang-redirect.ts）
    ['script', { type: 'text/javascript' }, createLangRedirectScript(viteBase)],
  ],
  themeConfig: {
    logo: siteAsset('images/logo.svg'),
    socialLinks: [
      { icon: 'github', link: 'https://github.com/hepengju/redis-me' },
      { icon: 'gitee', link: 'https://gitee.com/hepengju/redis-me' },
    ],
    search: {
      provider: 'local',
      options: {
        locales: {
          zh: {
            translations: {
              button: { buttonText: '搜索文档', buttonAriaLabel: '搜索文档' },
              modal: {
                noResultsText: '无法找到相关结果',
                resetButtonTitle: '清除查询条件',
                footer: { selectText: '选择', navigateText: '切换', closeText: '关闭' },
              },
            },
          },
        },
      },
    },
  },

  // 多语言设置, 其中英文为默认语言（重写路径）
  locales: {
    root: { label: 'English', lang: 'en-US' },
    zh: { label: '简体中文', lang: 'zh-Hans' }, // zh-Hans 简体中文
  },
  rewrites: { 'en/:rest*': ':rest*' },

  // 预加载文档里实际用到的高亮语言，避免搜索索引时 fallback 到 txt
  // conf：Redis 配置。Shiki 无此语法，用 bash 上色（指令、数字、字符串），角标仍显示 conf
  markdown: {
    languages: ['bash', 'rust', 'python', 'javascript', 'java', 'go', 'toml'],
    languageAlias: { conf: 'bash' },
  },

  // 每页补 canonical / 分享卡片；首页再加 SoftwareApplication，不改页面正文
  transformHead(ctx) {
    const rel = ctx.pageData.relativePath
    const isZh = rel === 'zh' || rel.startsWith('zh/')
    const path = rel.replace(/(^|\/)index\.md$/, '$1').replace(/\.md$/, '.html')
    const url = path === '' ? `${siteOrigin}/` : `${siteOrigin}/${path}`
    const image = `${siteOrigin}/images/${isZh ? 'light-zh.png' : 'light.png'}`
    const description = ctx.description || (isZh ? descriptionZh : descriptionEn)
    const head: HeadConfig[] = [
      ['link', { rel: 'canonical', href: url }],
      ['meta', { property: 'og:type', content: 'website' }],
      ['meta', { property: 'og:site_name', content: 'RedisME' }],
      ['meta', { property: 'og:locale', content: isZh ? 'zh_CN' : 'en_US' }],
      ['meta', { property: 'og:url', content: url }],
      ['meta', { property: 'og:title', content: ctx.title }],
      ['meta', { property: 'og:description', content: description }],
      ['meta', { property: 'og:image', content: image }],
      ['meta', { name: 'twitter:card', content: 'summary_large_image' }],
      ['meta', { name: 'twitter:title', content: ctx.title }],
      ['meta', { name: 'twitter:description', content: description }],
      ['meta', { name: 'twitter:image', content: image }],
    ]
    if (rel === 'index.md' || rel === 'zh/index.md') {
      head.push([
        'script',
        { type: 'application/ld+json' },
        JSON.stringify({
          '@context': 'https://schema.org',
          '@type': 'SoftwareApplication',
          name: 'RedisME',
          applicationCategory: 'DeveloperApplication',
          operatingSystem: 'Windows, macOS, Linux',
          offers: { '@type': 'Offer', price: '0', priceCurrency: 'USD' },
          license: 'https://www.gnu.org/licenses/gpl-3.0.html',
          url,
          downloadUrl: 'https://github.com/hepengju/redis-me/releases',
          codeRepository: 'https://github.com/hepengju/redis-me',
          description,
          inLanguage: isZh ? 'zh-Hans' : 'en-US',
          image,
          isAccessibleForFree: true,
        }).replace(/</g, '\\u003c'),
      ])
    }
    return head
  },

  // 显示最后更新时间
  lastUpdated: false,
  // future.md 是内部待办，不进导航；不排除的话会进 sitemap
  srcExclude: ['zh/changelog/future.md'],

  // Windows（Hyper-V/WSL 等）常保留 5172–5271，Vite 默认 5173 会 EACCES
  // fs.allow：文档页会 import 仓库 src/utils/redis/redis-install-gen.ts
  vite: {
    plugins: [plainTextUtf8()],
    server: { port: 33333, host: '127.0.0.1', fs: { allow: [repoRoot] } },
    preview: { port: 3333, host: '127.0.0.1' },
  },
})

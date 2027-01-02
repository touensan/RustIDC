import { generateSite } from './site/build.js'
import { loadLogo } from './site/logo.js'
import { publicDictionaries } from './site/public-dictionaries.js'
import { languages } from "./src/i18n/languages.js"
import { demo, demoBase } from './demo/plugin.js'
import { mkdirSync, readFileSync, writeFileSync, unlinkSync } from 'node:fs'
import { join } from 'node:path'
import vue from '@vitejs/plugin-vue'
import { defineConfig } from 'vite'

// Keep bundled notices and generate the public site next to the customer console.
function siteAndLicenses(management) {
  return {
    name: 'site-and-licenses',
    apply: 'build',
    enforce: 'post',
    writeBundle(options) {
      const dir = options.dir
      const html = readFileSync(join(dir, 'index.html'), 'utf8').replace(/"[^"]*\/site-logo"/,'"__SITE_LOGO__"')
      if (!html.includes('__SITE_LOGO__')) throw Error('Missing site logo placeholder')
      writeFileSync(join(dir, 'index.html'), html)
      const notices = [
        'LICENSE-TDesign',
        'LICENSE-Inter',
        'LICENSE-NotoSansSC',
        'src/i18n/flags/LICENSE',
        'node_modules/echarts/NOTICE',
        'node_modules/echarts/LICENSE',
        'node_modules/zrender/LICENSE',
      ].map((file) => file + '\n' + readFileSync(file, 'utf8')).join('\n\n')
      const file = join(dir, 'bundled-licenses.md')
      const bundled = readFileSync(file, 'utf8')
      if (!bundled.includes('vue') || !bundled.includes('tdesign')) throw Error('Incomplete dependency notices')
      const complete = notices + '\n\n' + bundled
      unlinkSync(file)
      writeFileSync(join(dir, 'licenses.txt'), complete)
      if (management) return
      for (const {key,tag} of languages.slice(1)) {
        const dict = JSON.parse(readFileSync('src/i18n/native/' + key + '.json', 'utf8'))
        const localized = html.replace('lang="zh-CN"', 'lang="' + tag + '"')
          .replace(/[㐀-䶿一-鿿]+/g, word => (dict[word] || word)
            .replaceAll('&', '&amp;').replaceAll('<', '&lt;').replaceAll('"', '&quot;'))
        mkdirSync(join(dir,key), {recursive:true})
        writeFileSync(join(dir,key,'index.html'),localized)
      }
      generateSite(dir, html)
    },
  }
}

// The customer build never contains operator code. The server hands out the
// management build only to signed-in administrators.
// Modes: production, management, demo, demo-management.
export default defineConfig(({ mode }) => {
  const management = mode.endsWith('management'), preview = mode.startsWith('demo')
  const source = name => join(process.cwd(), 'src', name)
  return {
    resolve: { alias: management
      ? { './App.vue': source('Workspace.vue'), './packs': source('i18n/staffPacks.js') }
      : { './admin/ExchangeDesk.vue': source('Empty.vue'), './Extensions.vue': source('Empty.vue') } },
    define: { __STAFF__: JSON.stringify(management), __LOGO__: JSON.stringify(loadLogo()) },
    publicDir: management ? false : 'public',
    plugins: [vue(), !management && publicDictionaries(), siteAndLicenses(management), preview && demo(management)],
    base: (preview ? demoBase : '/') + (management ? 'workspace/' : ''),
    build: {
      license: { fileName: 'bundled-licenses.md' },
      outDir: preview ? (management ? 'dist-demo/workspace' : 'dist-demo') : management ? 'dist-management' : 'dist',
      assetsInlineLimit: 1000000,
      rollupOptions: { output: { codeSplitting: management } },
    },
  }
})

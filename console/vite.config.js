import { generateSite } from './site/build.js'
import { languages } from "./src/i18n/languages.js"
import { mkdirSync, readFileSync, writeFileSync, unlinkSync } from 'node:fs'
import { join } from 'node:path'
import vue from '@vitejs/plugin-vue'
import { defineConfig } from 'vite'

// Keep bundled notices and generate the public site next to the private console.
function siteAndLicenses() {
  return {
    name: 'site-and-licenses',
    apply: 'build',
    enforce: 'post',
    writeBundle(options) {
      const dir = options.dir
      const html = readFileSync(join(dir, 'index.html'), 'utf8').replace('/site-logo','__SITE_LOGO__')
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
export default defineConfig({
  plugins: [vue(), siteAndLicenses()],
  base: '/',
  build: {
    license: { fileName: 'bundled-licenses.md' },
    outDir: 'dist',
    assetsInlineLimit: 1000000,
    rollupOptions: { output: { codeSplitting: false } },
  },
})

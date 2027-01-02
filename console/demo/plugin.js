import { copyFileSync, readFileSync, readdirSync, writeFileSync } from 'node:fs'
import { createHash } from 'node:crypto'
import { join } from 'node:path'

// 只在 demo 和 demo-management 两个构建模式启用。产物放在 GitHub Pages 的子目录下，不需要后端。
export const demoBase = process.env.DEMO_BASE || '/RustIDC/'
const demoOrigin = process.env.DEMO_ORIGIN || 'https://touensan.github.io'

// 页面目录后面必须紧跟引号、# 或 ?，免得把 /pricing/me 这类接口路径也改掉
const roots = '(?:assets|docs)/|(?:cloud|dedicated|game|storage|pricing|console|workspace|en|hk|jp|ko|fr|it|de|ru|vi)/(?=[\'"`#?])'
const pages = (dir, skip) => readdirSync(dir, { recursive: true, withFileTypes: true })
  .filter(f => f.isFile() && f.name !== 'demo.js' && /\.(html|js|css|xml|txt)$/.test(f.name))
  .map(f => join(f.parentPath, f.name)).filter(f => !skip || !f.startsWith(skip))

export function demo(management) {
  return {
    name: 'demo-site', apply: 'build', enforce: 'post',
    transform(code, id) {
      if (!id.endsWith('/i18n/languages.js')) return
      if (!code.includes("'/'+key+'/'") || !code.includes("'/console/'")) throw Error('语言路径写法已变，请更新 demo/plugin.js')
      return code.replace("'/'+key+'/'", `'${demoBase}'+key+'/'`).replace("'/console/'", `'${demoBase}console/'`)
    },
    // site-and-licenses 也用 writeBundle，closeBundle 确保在它之后。
    closeBundle() {
      const dir = management ? 'dist-demo/workspace' : 'dist-demo'
      const script = ['data', 'api', 'install'].map(name => readFileSync(`demo/${name}.js`, 'utf8')).join('\n')
      const revision = createHash('sha256').update(script).digest('hex').slice(0, 12)
      if (!management) {
        writeFileSync(join(dir, 'demo.js'), '(()=>{\n' + script.replaceAll('__DEMO_BASE__', demoBase).replaceAll('__DEMO_REVISION__', revision) + '\n})()\n')
        copyFileSync('src/branding/logo.svg', join(dir, 'site-logo.svg'))
        writeFileSync(join(dir, '.nojekyll'), '')
        writeFileSync(join(dir, '404.html'), `<!doctype html><meta charset="utf-8"><title>页面不存在</title><meta http-equiv="refresh" content="0;url=${demoBase}">`)
      }
      for (const file of pages(dir, management ? '' : 'dist-demo/workspace')) {
        if (file.endsWith('404.html')) continue
        let text = readFileSync(file, 'utf8')
        if (file.endsWith('.html')) {
          text = text.replaceAll('__SITE_NAME__', 'RustIDC').replaceAll('__SITE_LOGO__', '/site-logo.svg').replace(/(["'])\/site-logo\1/g, '$1/site-logo.svg$1')
            .replace(/\b(href|src|data-guide)="\/(?!\/)/g, (all, name) => `${name}="${demoBase}`).replaceAll(`"${demoBase}${demoBase.slice(1)}`, `"${demoBase}`)
            .replace(/<head>/, `<head>\n  <script src="${demoBase}demo.js?${revision}"></script>`)
          if (!text.includes('name="robots"')) text = text.replace('<head>', '<head>\n  <meta name="robots" content="noindex">')
        } else if (/\.(js|css)$/.test(file)) {
          // 左括号只在样式里算路径，脚本里可能是正则
          text = text.replace(new RegExp((file.endsWith('.css') ? '([\'"(])' : '([\'"`])') + '/(' + roots + ')', 'g'), `$1${demoBase}$2`).replaceAll("location.pathname==='/'", `location.pathname==='${demoBase}'`)
        }
        text = text.replaceAll('https://idc.example.invalid/', demoOrigin + demoBase).replaceAll('https://idc.example.invalid', demoOrigin + demoBase.slice(0, -1))
          .replaceAll('idc.example.invalid', 'idc.example.com').replaceAll(/\.(txt|xml)$/.test(file) ? '__SITE_NAME__' : '\0', 'RustIDC')
        writeFileSync(file, text)
      }
    },
  }
}

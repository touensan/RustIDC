// 改完前端跑一次：node demo/check.mjs
// 找出页面里用到、演示站却没有假接口的地址。有遗漏时退出码为 1。
import { readFileSync, readdirSync } from 'node:fs'
import { join } from 'node:path'

const source = readFileSync(new URL('api.js', import.meta.url), 'utf8')
const known = [...source.matchAll(/'(?:GET|POST|PATCH|DELETE) ([\w/*-]+)'/g)].map(m => m[1])
for (const m of source.matchAll(/^for \(const key of \[(.*?)\]/gm)) known.push(...[...m[1].matchAll(/'([^']+)'/g)].map(x => x[1]))
// 两边都可能有运行时才知道的一段：接口里写 *，页面里记作 x
const same = (k, path) => { const a = k.split('/'), b = path.split('/'); return a.length === b.length && a.every((part, i) => part === '*' || b[i] === 'x' || part === b[i]) }
const covered = path => known.some(k => same(k, path) || (path.endsWith('/') && k.startsWith(path)))
const root = new URL('../src', import.meta.url).pathname, missing = []
for (const entry of readdirSync(root, { recursive: true, withFileTypes: true })) {
  if (!entry.isFile() || !/\.(vue|js)$/.test(entry.name)) continue
  const file = join(entry.parentPath, entry.name), text = readFileSync(file, 'utf8')
  for (const m of text.matchAll(/\bapi\(\s*(['"])\/([^'"]+)\1((?:\s*\+\s*(?:encodeURIComponent\([^)]*\)|[\w.]+|'[^']*'))*)/g)) {
    const tail = [...m[3].matchAll(/\+\s*(encodeURIComponent\([^)]*\)|[\w.]+|'[^']*')/g)].map(x => x[1].startsWith("'") ? x[1].slice(1, -1) : 'x').join('')
    const path = (m[2] + tail).split('?')[0]
    // 后面还接着运行时才知道的片段时，只核对已知的前半段
    const open = /^\s*\+/.test(text.slice(m.index + m[0].length)) || /^admin\/x$/.test(path)
    const head = path === 'admin/x' ? 'admin/' : path
    if (!(open ? known.some(k => RegExp('^' + head.split('/').map(s => s === 'x' ? '[^/]+' : s).join('/')).test(k)) : covered(path))) missing.push(file.slice(root.length + 1) + '  ' + path)
  }
}
// 官网首页的脚本写法不同，单独核对
for (const m of readFileSync(new URL('../site/site.js', import.meta.url), 'utf8').matchAll(/(?:request\('|\/api\/v1\/)([\w/-]+)'/g)) if (!covered(m[1])) missing.push('site.js  ' + m[1])
if (missing.length) { console.error('演示站缺少假接口：\n' + [...new Set(missing)].join('\n')); process.exit(1) }
console.log('演示站接口齐全，共 ' + known.length + ' 条')

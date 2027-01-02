import { existsSync, readFileSync } from 'node:fs'
import { join } from 'node:path'

// Optional site artwork, chosen per build: RUSTIDC_LOGO is a folder with full.svg, compact.svg and logo.css.
// Without it every page keeps the built-in icon and site name.
export function loadLogo() {
  const dir = process.env.RUSTIDC_LOGO
  if (!dir) return null
  const read = name => readFileSync(join(dir, name), 'utf8').trim()
  const art = { full: read('full.svg'), compact: read('compact.svg'), css: read('logo.css') }
  for (const key of ['full', 'compact'])
    if (!/^<svg [^>]*viewBox="[^"]+"[^>]*>[\s\S]*<\/svg>$/.test(art[key]) || /<script|<foreignObject|\son\w+=|https?:\/\/(?!www\.w3\.org\/2000\/svg)/i.test(art[key]))
      throw Error('RUSTIDC_LOGO 中的 ' + key + '.svg 不是可内嵌的独立 SVG')
  if (/<|@import|url\(/i.test(art.css)) throw Error('RUSTIDC_LOGO 中的 logo.css 含有外部引用')
  // Mail clients drop SVG, so messages carry the same animation as a GIF on a solid colour.
  const gif = join(dir, 'mail.gif')
  if (existsSync(gif)) {
    art.mail = { gif: readFileSync(gif), color: read('mail.color') }
    if (art.mail.gif.toString('latin1', 0, 6) !== 'GIF89a' || art.mail.gif.length > 400000 || !/^#[0-9a-f]{6}$/i.test(art.mail.color))
      throw Error('RUSTIDC_LOGO 中的 mail.gif 或 mail.color 无效')
  }
  return art
}
// Two copies on one page need their own element IDs.
export const renameIds = (svg, prefix) => svg.replace(/(id="|href="#|url\(#)/g, '$1' + prefix)

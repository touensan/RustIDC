import preset1 from './assets/avatars/preset-1.webp'
import preset2 from './assets/avatars/preset-2.webp'
import preset3 from './assets/avatars/preset-3.webp'
import preset4 from './assets/avatars/preset-4.webp'
import preset5 from './assets/avatars/preset-5.webp'
import preset6 from './assets/avatars/preset-6.webp'
import preset7 from './assets/avatars/preset-7.webp'
import preset8 from './assets/avatars/preset-8.webp'
import preset9 from './assets/avatars/preset-9.webp'
import preset10 from './assets/avatars/preset-10.webp'

export const AVATAR_COUNT = 10
const presets = [preset1, preset2, preset3, preset4, preset5, preset6, preset7, preset8, preset9, preset10]

export function normalizePreset(n) {
  const key=String(n ?? '')
  if (/^(?:[1-9]|10)$/.test(key)) return Number(key)
  let hash=0
  for (const char of key) hash=(Math.imul(hash,31)+char.codePointAt(0))>>>0
  return hash%AVATAR_COUNT+1
}
export function qqAvatarFromEmail(email) {
  const qq=/^([1-9][0-9]{4,11})@qq\.com$/i.exec(email)?.[1]
  return qq ? `https://q1.qlogo.cn/g?b=qq&nk=${qq}&s=100` : ''
}
export function resolveAvatar(avatar,seed,email) {
  const preset=typeof avatar==='object' ? avatar?.presetId : avatar
  const presetId=normalizePreset(/^(?:[1-9]|10)$/.test(preset) ? preset : seed)
  const presetSrc=presets[presetId-1]
  if (avatar?.kind==='custom' && /^\/api\/v1\/avatars\/[\w-]+\?v=[\w.-]+$/.test(avatar.url))
    return {presetId,presetSrc,kind:'custom',url:avatar.url}
  const url=!avatar ? qqAvatarFromEmail(email) :
    avatar.kind==='qq' && /^https:\/\/q1\.qlogo\.cn\/g\?b=qq&nk=[1-9]\d{4,11}&s=100$/.test(avatar.url) ? avatar.url : ''
  return {presetId,presetSrc,kind:url?'qq':'preset',url}
}

export async function cropAvatar(file) {
  const invalid='请选择有效的 PNG、JPEG 或 WebP 图片'
  if (!['image/png','image/jpeg','image/webp'].includes(file.type)) throw Error(invalid)
  const bytes=new Uint8Array(await file.slice(0,12).arrayBuffer())
  const header=String.fromCharCode(...bytes)
  if (!(header.startsWith('\x89PNG\r\n\x1a\n') || header.startsWith('\xff\xd8\xff') ||
    (header.startsWith('RIFF') && header.slice(8)==='WEBP'))) throw Error(invalid)
  const image=await createImageBitmap(file).catch(()=>{throw Error(invalid)})
  const canvas=document.createElement('canvas')
  canvas.width=canvas.height=256
  try {
    const {width,height}=image, side=Math.min(width,height)
    canvas.getContext('2d').drawImage(image,(width-side)/2,(height-side)/2,side,side,0,0,256,256)
  } finally { image.close() }
  const dataBase64=canvas.toDataURL('image/png').split(',')[1]
  if (!dataBase64 || atob(dataBase64).length>512*1024) throw Error('裁切后图片不能超过 512 KiB')
  return {mime:'image/png',dataBase64}
}

import { registerProducts } from './i18n/catalog'
// The cashier first opens a same-site endpoint, never a URL supplied by an upstream.
export function isCashierLink(value) {
  const prefix = location.origin + '/api/v1/epay/pay/'
  return location.protocol === 'https:' && typeof value === 'string'
    && value.startsWith(prefix) && /^[a-f0-9]{32}$/.test(value.slice(prefix.length))
}
export function uuid() {
  if (crypto.randomUUID) return crypto.randomUUID()
  const bytes = crypto.getRandomValues(new Uint8Array(16))
  bytes[6] = (bytes[6] & 15) | 64
  bytes[8] = (bytes[8] & 63) | 128
  return Array.from(bytes, (b,i) => ([4,6,8,10].includes(i) ? '-' : '') + b.toString(16).padStart(2,'0')).join('')
}

export async function api(path, body = undefined, method = body === undefined ? 'GET' : 'POST', key) {
  const url = new URL('/api/v1' + path, location.origin)
  if (!/^\/(?!\/)/.test(path) || url.origin !== location.origin || !url.pathname.startsWith('/api/v1/'))
    throw Error('请求路径无效')
  const write = method !== 'GET'
  const headers = write ? {
    'X-RustIDC': '1', 'Content-Type': 'application/json', 'Idempotency-Key': key || uuid(),
  } : {}
  const controller = new AbortController()
  const timer = setTimeout(() => controller.abort(), 30000)
  try {
    const res = await fetch(url, {
      method, headers, credentials: 'same-origin', mode: 'same-origin', redirect: 'error',
      cache: 'no-store', signal: controller.signal, body: write ? JSON.stringify(body ?? {}) : undefined,
    })
    const data = res.status === 204 ? {} : await res.json().catch(() => null)
    if (!res.ok || !data) {
      if (res.status === 401 && !path.startsWith('/auth/')) window.dispatchEvent(new Event('session-ended'))
      throw Object.assign(Error(data?.message || '请求失败，请重试'), {
        status: res.ok ? 0 : res.status, code: data?.code,
      })
    }
    if(path==='/auth/logout'){
      // Notify other tabs only once the server has invalidated this cookie.
      try { localStorage.setItem('rustidc-signout', String(Date.now())) } catch {}
    }
    if(!write) registerProducts(path,data)
    return data
  } catch (e) {
    if (e.status !== undefined) throw e
    throw Object.assign(Error(write ? '未收到提交结果，请刷新核对状态' : '网络异常，请重试'), { status: 0 })
  } finally {
    clearTimeout(timer)
  }
}

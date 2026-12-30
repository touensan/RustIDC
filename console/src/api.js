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

// Event-driven forms can observe errors for their own request while the parent
// retains its existing save, idempotency and refresh lifecycle.
// Console's legacy /site read shares the public settings loaded at startup.
let bootSite
export function shareSite(request) {
  bootSite = request
}
const impersonationKey = 'rustidc_impersonation'
function removeLegacyKeys() {
  for (const key of ['rustidc_impersonation_token','impersonationToken','impersonationExpiry'])
    sessionStorage.removeItem(key)
}
export function setImpersonationState({token, expiresAt}) {
  sessionStorage.setItem(impersonationKey, JSON.stringify({token, expiresAt}))
  removeLegacyKeys()
}
export function getImpersonationState() {
  try {
    const saved = sessionStorage.getItem(impersonationKey)
    if (saved) {
      const state=JSON.parse(saved)
      return typeof state?.token === 'string' ? state : {}
    }
    const token = sessionStorage.getItem('rustidc_impersonation_token') || sessionStorage.getItem('impersonationToken')
    if (token) {
      const state = {token, expiresAt:Number(sessionStorage.getItem('impersonationExpiry'))}
      setImpersonationState(state)
      return state
    }
  } catch {}
  return {}
}
export function clearImpersonationState(token) {
  try {
    if (token && getImpersonationState().token !== token) return
    sessionStorage.removeItem(impersonationKey)
    removeLegacyKeys()
  } catch {}
}
const publicAuth = new Set(['/public/site','/public/agreements','/auth/login','/auth/register','/auth/register/email-code','/auth/login/email-code','/auth/login/email','/auth/password/reset-code','/auth/password/reset','/auth/state'])
const confirmationCodes = new Set(['MFA_REQUIRED','MFA_INVALID','CONFIRM_FAILED','MFA_ENROLLMENT_REQUIRED'])
const errorHandlers = new WeakMap()
export function onRequestError(body, handler) {
  errorHandlers.set(body, handler)
  return body
}

export function api(path, body = undefined, method = body === undefined ? 'GET' : 'POST', key) {
  return request(path,body,method,key,false)
}
export function downloadAttachment(path) {
  return request(path,undefined,'GET',undefined,true)
}
async function request(path,body,method,key,binary) {
  if (path === '/site' && method === 'GET' && bootSite) return bootSite
  const url = new URL('/api/v1' + path, location.origin)
  if (!/^\/(?!\/)/.test(path) || url.origin !== location.origin || !url.pathname.startsWith('/api/v1/'))
    throw Error('请求路径无效')
  const write = method !== 'GET'
  const headers = write ? {
    'X-RustIDC': '1', 'Content-Type': 'application/json', 'Idempotency-Key': key || uuid(),
  } : {}
  const {token} = getImpersonationState()
  if (token?.trim()) headers['X-Impersonation-Token'] = token.trim()
  const controller = new AbortController()
  const timer = setTimeout(() => controller.abort(), 30000)
  try {
    const res = await fetch(url, {
      method, headers, credentials: 'same-origin', mode: 'same-origin', redirect: 'error',
      cache: 'no-store', signal: controller.signal, body: write ? JSON.stringify(body ?? {}) : undefined,
    })
    if (binary && res.ok && !/^application\/json\b/i.test(res.headers.get('content-type') || ''))
      return await res.blob()
    const data = res.status === 204 ? {} : await res.json().catch(() => null)
    if (token && res.status === 401 && !confirmationCodes.has(data?.code) && !data?.details?.mfaRequired)
      clearImpersonationState(token)
    if (!res.ok || !data) {
      // Challenge and confirmation failures belong to the submitting form.
      if (path.startsWith('/admin/') && data?.code === 'MFA_ENROLLMENT_REQUIRED')
        window.dispatchEvent(new Event('admin-mfa-required'))
      if (res.status === 401 && !publicAuth.has(path.split('?')[0]) && !confirmationCodes.has(data?.code) && !data?.details?.mfaRequired)
        window.dispatchEvent(new Event('session-ended'))
      throw Object.assign(Error(data?.message || '请求失败，请重试'), {
        status: res.ok ? 0 : res.status, code: data?.code, details: data?.details,
      })
    }
    if (token && path === '/auth/state' && !data.user?.impersonating) clearImpersonationState(token)
    if(path==='/auth/impersonation/end') clearImpersonationState(token)
    if(path==='/auth/logout'){
      // Notify other tabs only once the server has invalidated this cookie.
      try { localStorage.setItem('rustidc-signout', String(Date.now())) } catch {}
    }
    if(!write) registerProducts(path,data)
    return data
  } catch (e) {
    const error = e.status !== undefined ? e :
      Object.assign(Error(write ? '未收到提交结果，请刷新核对状态' : '网络异常，请重试'), { status: 0 })
    errorHandlers.get(body)?.(error)
    throw error
  } finally {
    if (path === '/auth/logout') clearImpersonationState(token)
    clearTimeout(timer)
  }
}

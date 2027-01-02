import { inject, watch } from 'vue'

// 后台页面顶部的“刷新”更新 updated，页内各模块跟着重新读取。
// 不在后台页面里时返回 false，模块自己显示刷新按钮。
export const pageUpdated = Symbol('pageUpdated')
export function onPageRefresh(load) {
  const updated = inject(pageUpdated, null)
  if (updated) watch(updated, () => load())
  return !!updated
}

// A tab can receive HTML and its versioned assets from different releases.
(() => {
  function recover() {
    if (!document.body) {
      document.addEventListener('DOMContentLoaded', recover, {once: true})
      return
    }
    if (document.getElementById('asset-recovery')) return
    const dialog = document.createElement('dialog')
    dialog.id = 'asset-recovery'
    dialog.textContent = '页面资源加载失败，网站可能刚刚更新。请刷新后重试。'
    const retry = document.createElement('button')
    retry.textContent = '刷新页面'
    retry.onclick = () => location.reload()
    dialog.append(retry)
    document.body.append(dialog)
    dialog.showModal()
  }
  window.addEventListener('vite:preloadError', recover)
  window.addEventListener('error', ({target}) => {
    if ((target instanceof HTMLScriptElement && target.type === 'module') ||
        (target instanceof HTMLLinkElement && target.rel === 'stylesheet')) recover()
  }, true)
})()

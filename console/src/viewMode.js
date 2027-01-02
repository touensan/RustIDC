import { computed, ref } from 'vue'

// 卡片和列表的选择全站共用，记在浏览器里。没选过时，手机用卡片，电脑用各页自己的默认。
const KEY = 'rustidc-list-view'
const narrow = matchMedia('(max-width:760px)')
const phone = ref(narrow.matches), picked = ref('')
narrow.addEventListener('change', e => { phone.value = e.matches })
try { if (['card', 'list'].includes(localStorage.getItem(KEY))) picked.value = localStorage.getItem(KEY) } catch {}

export const useView = (fallback = 'list') => computed({
  get: () => picked.value || (phone.value ? 'card' : fallback),
  set(mode) {
    picked.value = mode
    try { localStorage.setItem(KEY, mode) } catch {}
  },
})

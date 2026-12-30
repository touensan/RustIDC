<script setup>
defineProps({type:String})
</script>
<template>
  <svg width="26" height="26" viewBox="0 0 32 32" fill="none" style="flex:none" aria-hidden="true">
    <g v-if="type==='alipay'">
      <rect x="1" y="1" width="30" height="30" rx="7" fill="#1478f6"/>
      <path d="M7 9h18M16 5v8M9 13h12c-1.6 6.7-6.7 12.1-11.6 12.1-5.8 0-5.8-7.5.8-7.5 5.2 0 12.9 5.3 20.7 6.6" stroke="white" stroke-width="2.1" stroke-linejoin="round"/>
    </g>
    <g v-else-if="type==='wechat'">
      <path d="M6 22C-4 14 3 4 14 4c6.8 0 12 4 12 9-10-2-15 5-13 11l-3-.5-5 2z" fill="#14b967"/>
      <path d="M30 21c0 2.4-1.2 4.2-3.1 5.6l.8 3.2-3.7-2C12 30 9 15 21.8 14 26 13.7 30 16.8 30 21Z" fill="#14b967"/>
      <g fill="white"><circle cx="9.5" cy="12" r="1.45"/><circle cx="18" cy="12" r="1.45"/><circle cx="19" cy="20" r="1.2"/><circle cx="25" cy="20" r="1.2"/></g>
    </g>
    <g v-else stroke="var(--mint-link)" stroke-width="2.3" stroke-linejoin="round" stroke-linecap="round">
      <path d="m3 11 13-7 13 7H3Zm1 16h24M7 15v8m6-8v8m6-8v8m6-8v8"/>
    </g>
  </svg>
</template>

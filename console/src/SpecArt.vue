<script setup>
defineProps({ compact: Boolean })
</script>
<template>
  <svg aria-hidden="true" viewBox="0 0 88 66" :width="compact?46:78" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linejoin="round" stroke-linecap="round" style="flex:none">
    <g stroke="var(--sub)">
      <path d="M6 22 22 10h34l-14 12H6v32h36l14-10V10M42 22v32"/>
      <path d="M6 33h36l14-12M6 44h36l14-12M25 28h10M25 39h10M25 49h10" opacity=".65"/>
      <path stroke="#129477" stroke-width="3" d="M12 28h.2M12 39h.2M12 49h.2"/>
    </g>
    <g transform="translate(50 19) rotate(7 15 18)">
      <rect x="1" y="2" width="31" height="40" rx="4" fill="var(--surface)"/>
      <rect x="10" y="0" width="13" height="5" rx="2" fill="var(--surface)"/>
      <path stroke="#139478" d="m6 13 2 2 4-5m-6 12 2 2 4-5m-6 12 2 2 4-5"/>
      <path d="M16 13h10m-10 9h10m-10 9h7"/>
    </g>
  </svg>
</template>

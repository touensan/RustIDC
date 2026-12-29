<script setup>
defineProps({ type: { type: String, required: true } })
</script>

<template>
  <svg
    class="productMark"
    viewBox="0 0 32 32"
    fill="none"
    stroke="currentColor"
    stroke-width="1.65"
    stroke-linejoin="round"
    stroke-linecap="round"
    aria-hidden="true"
    focusable="false"
  >
    <template v-if="type === 'rcs'">
      <path d="M3.5 10 8 4.5h16l4.5 5.5v16.5h-25Z" />
      <path d="M3.5 10h25m-25 8.25h25M8 14.1h1m-1 8.25h1m10-8.25h5m-5 8.25h5" />
    </template>
    <template v-else-if="type === 'gpu'">
      <rect x="2.75" y="4.5" width="26.5" height="18.5" rx="1.75" />
      <path d="M16 23v4.5m-6 0h12M9 17l5-8 5 8H9Zm10-6 4 6" />
    </template>
    <template v-else-if="type === 'rvh'">
      <rect x="3" y="5" width="26" height="22" rx="1.7" />
      <path d="M3 11h26m-22-3h.25m3.25 0h.25M12 16l-3.5 3 3.5 3m8-6 3.5 3-3.5 3m-3-7-2 8" />
    </template>
    <template v-else-if="type === 'domain'">
      <circle cx="16" cy="16" r="12.75" />
      <ellipse cx="16" cy="16" rx="5.8" ry="12.75" />
      <path d="M3.25 16h25.5M6.5 7.6Q16 12.5 25.5 7.6M6.5 24.4Q16 19.5 25.5 24.4" stroke-width="1.35" />
    </template>
    <template v-else-if="type === 'ssl'">
      <path d="M16 2.75 27 7v7.5c0 6.4-4.1 11.6-11 14.8C9.1 26.1 5 20.9 5 14.5V7Z" />
      <circle cx="16" cy="13.5" r="3" />
      <path d="M16 16.5v4" />
    </template>
    <template v-else-if="type === 'cdn'">
      <circle cx="16" cy="5.5" r="3.1" />
      <circle cx="5.75" cy="23.25" r="3.1" />
      <circle cx="26.25" cy="23.25" r="3.1" />
      <path d="M16 8.6V17L8.5 21.6M16 17l7.5 4.6M4 17.2A12 12 0 0 1 10 6.6M22 6.6a12 12 0 0 1 6 10.6M11.5 28a12 12 0 0 0 9 0" />
    </template>
    <template v-else-if="type === 'rgs'">
      <path d="M10.5 7.5h11c3.3 0 5 2.1 5.9 5.5l2 8.1c.9 4.1-3.2 5.7-5.8 3.1L19.5 20h-7l-4.1 4.2c-2.6 2.6-6.7 1-5.8-3.1l2-8.1c.9-3.4 2.6-5.5 5.9-5.5Z" />
      <path d="M8 14h5m-2.5-2.5v5M20 15.5h.3m3-3h.3" />
    </template>
    <template v-else-if="type === 'rbm'">
      <rect x="6" y="3" width="20" height="25" rx="1.5" />
      <path d="M6 11h20M6 19h20M10 7h3m-3 8h3m-3 8.5h3M21.5 7h.25m-.25 8h.25m-.25 8.5h.25M9 28v1.5M23 28v1.5" />
    </template>
    <template v-else>
      <path d="M16 2.5 28 9v14l-12 6.5L4 23V9L16 2.5ZM4 9l12 6.5L28 9M16 15.5v14" />
      <path d="m10 5.75 12 6.5v5.25" />
    </template>
  </svg>
</template>

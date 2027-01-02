<script setup>
import {siteName as defaultSiteName, siteLogo} from './brand.js'
import BrandLogo from './BrandLogo.vue'
defineEmits(['retry'])
</script>

<template>
  <main class="startupError" role="alert">
    <BrandLogo full><img :src="siteLogo" width="46" height="46" :alt="defaultSiteName"></BrandLogo>
    <h1>暂时无法打开控制台</h1>
    <p>请检查网络连接，或稍后重试。</p>
    <t-button theme="primary" @click="$emit('retry')">
      <template #icon><Glyph n="Refresh" /></template>重新加载
    </t-button>
  </main>
</template>

<style scoped>
.startupError { min-height:100vh;min-height:100dvh;display:flex;flex-direction:column;justify-content:center;align-items:center;padding:24px;text-align:center }
h1 { margin:18px 0 6px;font-size:18px;font-weight:600 }
p { margin:0 0 20px;color:var(--sub);font-size:14px }
.startupError .t-button { min-height:40px;padding-inline:20px }
</style>

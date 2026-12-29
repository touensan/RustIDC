<script setup>
import {copy} from './cloud'
import {time,expiring} from './model'

defineProps({host:Object,owner:String})
</script>
<template>
  <div class="hostSummary">
    <div><small>公网 IP</small>
      <button v-if="host.ip" class="link" aria-label="复制公网 IP" @click="copy(host.ip)">{{host.ip}} <Glyph n="Copy"/></button><span v-else>待分配</span>

    </div>
    <div><small>{{owner?'所属客户':'系统镜像'}}</small>{{owner||host.image||'—'}}</div>
    <div><small>到期时间</small><span :class="{soon:host.expires&&expiring(host)}">{{host.expires?time(host.expires):'—'}}</span></div>
  </div>
</template>
<style scoped>
.hostSummary{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(100%,205px),1fr));gap:14px 20px;align-items:start;background:var(--soft);border-radius:8px;padding:14px 16px;overflow-wrap:anywhere;line-height:1.55;font-size:14px}
small{display:block;color:var(--sub);margin-bottom:3px;font-size:13px}
button{max-width:100%;overflow-wrap:anywhere;white-space:normal}

@media(max-width:600px){.hostSummary{gap:9px;padding:12px}.hostSummary>div{display:flex;flex-wrap:wrap;align-items:baseline}small{width:72px;margin:0}}
</style>

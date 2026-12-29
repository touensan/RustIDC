<script setup>
import { computed } from 'vue'
import { useCloud } from './cloud'
import { time } from './model'
const props = defineProps({ r: Object, sku: Object })
const emit = defineEmits(['tab'])
const c = useCloud()
const stage = computed(() => ['待验证', '已签发', '已部署'].indexOf(props.r.status) + 1)
</script>
<template>
  <div class="sslProgress" v-if="r.type === 'ssl'">
    <div
      v-for="(step, i) in ['申请证书', '域名验证', '证书签发', '部署证书']"
      :key="step"
      :class="{
        done: i === 0 || (i === 1 && stage > 1) || (i === 2 && stage > 1) || stage === 3,
        current: (i === 1 && stage === 1) || (i === 3 && stage === 2),
      }"
    >
      <span
        ><Glyph v-if="i === 0 || (i <= 2 && stage > 1) || stage === 3" n="Check" /><template v-else>{{
          i + 1
        }}</template></span
      >{{ step }}
    </div>
  </div>
  <div v-else-if="r.type === 'domain'" class="dnsSummary">
    <div>
      <Glyph n="Earth" /><span
        >DNS 服务<b>{{ r.dnsProvider }} · {{ sku.name }}</b></span
      >
    </div>
    <div>
      <Glyph n="File" /><span
        >生效记录<b>{{ r.dns.filter((x) => x.enabled).length }} / {{ r.dns.length }} 条</b></span
      >
    </div>
    <div>
      <Glyph n="Secured" /><span
        >域名保护<b>{{ r.locked ? '已开启转移锁' : '转移锁已关闭' }}</b></span
      >
    </div>
    <button class="link" @click="emit('tab', '安全设置')">管理保护 <Glyph n="ChevronRight" /></button>
  </div>
  <div class="dnsSummary" v-else-if="r.type === 'gpu'">
    <div><span>操作系统<b>{{ r.image }}</b></span></div>
    <div><span>桌面分辨率<b>{{ r.resolution }}</b></span></div>
    <div>
      <span>最近连接
        <b v-if="r.sessions.length" class="lastSession">
          <time>{{ time(r.sessions[0].time) }}</time>
          <span>{{ r.sessions[0].protocol }}</span>
        </b>
        <b v-else>暂无记录，支持浏览器与 RDP</b>
      </span>
    </div>
    <button class="link" @click="emit('tab', '连接管理')">管理连接 <Glyph n="ChevronRight" /></button>
  </div>
  <div class="dnsSummary" v-else-if="r.type === 'rvh'">
    <div>
      <Glyph n="Internet" /><span
        >已绑定域名<b>{{ r.sites.length }} 个</b></span
      >
    </div>
    <div>
      <Glyph n="LockOn" /><span
        >HTTPS 证书<b>{{ c.db.resources.some((x) => x.target === r.id) ? '已部署' : '未部署' }}</b></span
      >
    </div>
    <div>
      <Glyph n="History" /><span
        >最近备份<b>{{ r.snapshots.length ? time(r.snapshots[0].time) : '暂无备份' }}</b></span
      >
    </div>
    <button class="link" @click="emit('tab', '域名绑定')">管理域名 <Glyph n="ChevronRight" /></button>
  </div>
</template>

<script setup>
import InstanceStatus from './InstanceStatus.vue'
import { useCloud, copy } from './cloud'
import { icons, titles, date, days, expiring } from './model'
const props = defineProps({ rows: Array, compact: Boolean, type: String })
const c = useCloud()
const headers = ['实例名称 / ID', '配置 / 系统', '地域 / 公网 IP', '实例状态', '到期时间']
</script>
<template>
  <div v-if="!rows.length" class="empty"><Glyph n="Folder" />暂无符合条件的资源</div>
  <div v-else class="tableWrap" :class="{ inventoryGrid: !compact }">
    <table class="resources" :class="{ small: compact }">
      <thead>
        <tr>
          <th
            v-for="h in compact
              ? ['资源名称', '产品类型', '状态', '到期时间']
              : !type
                ? ['资源名称 / ID', '产品类型', '地域 / 公网 IP', '状态', '到期时间']
                : headers"
            :key="h"
          >
            {{ h }}
          </th>
          <th>操作</th>
        </tr>
      </thead>
      <tbody>
        <tr v-for="r in rows" :key="r.id">
          <td>
            <div class="resourceName">
              <Glyph v-if="compact || !type" :n="icons[r.type]" />
              <div>
                <button translate="no" class="link name" :title="r.name" @click="c.detail(r)">{{ r.name }}</button>
                <small v-if="!compact">
                  <span translate="no" :title="r.id">{{ r.id }}</span>
                  <button aria-label="复制 ID" @click="copy(r.id)"><Glyph n="Copy" /></button>
                </small>
              </div>
            </div>
          </td>
          <td v-if="compact || !type">{{ r.productCategory || titles[r.type] }}</td>
          <template v-if="!compact">
            <td v-if="type" :title="r.spec">{{ r.spec }}<small>{{ r.image }}</small></td>
            <td>
              {{ r.region }}
              <small v-if="type || r.ip" class="address">
                <span translate="no" :title="r.ip">{{ r.ip || '—' }}</span>
                <button v-if="r.ip" aria-label="复制 IP" @click="copy(r.ip)"><Glyph n="Copy" /></button>
              </small>
            </td>
          </template>
          <td>
            <InstanceStatus :row="r"/>
          </td>
          <td :class="{ soon: expiring(r) }">
            {{ r.expires ? date(r.expires) : '—'
            }}<small v-if="!compact && r.expires">{{
              days(r) <= 0 ? '已到期' : expiring(r) ? days(r) + ' 天后到期' : r.auto ? '自动续费' : '手动续费'
            }}</small>
          </td>
          <td>
            <div class="links">
              <button class="link" @click="c.detail(r)">管理</button>
              <button v-if="!compact && c.canRenew(r)" class="link" @click="c.renew(r)">续费</button>
            </div>
          </td>
        </tr>
      </tbody>
    </table>
  </div>
</template>

<style scoped>
.inventoryGrid { font-variant-numeric:tabular-nums; }
.inventoryGrid .name { font-weight:600; }
.inventoryGrid td small { align-items:center; }
.inventoryGrid td small button {
  display:inline-grid;
  place-items:center;
  flex:none;
  width:20px;
  height:20px;
  border-radius:4px;
  color:var(--sub);
}
.inventoryGrid td small button:hover { color:var(--accent); background:var(--light); }
.inventoryGrid .address { color:var(--sub); }
.inventoryGrid .links .link { text-decoration:none; }
.inventoryGrid .links .link:hover { text-decoration:underline; }
.inventoryGrid :deep(.instanceStatus) { flex-direction:column; align-items:flex-start; }
.inventoryGrid :deep(.instanceStatus > span) { border-radius:5px; padding:1px 8px; }
:root[theme-mode="dark"] .inventoryGrid :deep(.instanceStatus .healthy) { color:#62dfad; }
@media (min-width:651px) {
  .inventoryGrid { border:1px solid var(--edge); }
  .inventoryGrid th { padding-block:11px; }
  .inventoryGrid td { padding-block:9px; }
  .inventoryGrid tr:last-child td { border-bottom:0; }
  .inventoryGrid .resourceName > div { min-width:0; max-width:245px; }
  .inventoryGrid td small span { overflow:hidden; text-overflow:ellipsis; }
  .inventoryGrid th:last-child, .inventoryGrid td:last-child { padding-inline-end:18px; text-align:end; }
  .inventoryGrid .links { justify-content:flex-end; }
}
@media (max-width:650px) {
  .inventoryGrid .resources tr { grid-template-columns:minmax(0,1fr) minmax(0,46%); }
  .inventoryGrid :deep(.instanceStatus) { align-items:flex-end; max-width:100%; }
  .inventoryGrid :deep(.instanceStatus > span) { white-space:normal; max-width:100%; }
  .inventoryGrid td small button { width:26px; height:26px; color:var(--accent); }
  .inventoryGrid .address span { min-width:0; }
  .inventoryGrid .links { flex-wrap:wrap; justify-content:flex-end; }
}
</style>

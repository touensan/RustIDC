<script setup>
import InstanceStatus from './InstanceStatus.vue'
import { useCloud, copy } from './cloud'
import { icons, titles, date, days, expiring } from './model'
const props = defineProps({ rows: Array, compact: Boolean, type: String, view: String })
const c = useCloud()
const place = '地域 / 公网 IP'
</script>
<template>
  <div v-if="!rows.length" class="empty"><Glyph n="Folder" />暂无符合条件的资源</div>
  <div v-else class="tableWrap" :class="{ inventoryGrid: !compact }" :data-view="compact ? null : view">
    <table class="resources" :class="compact ? 'small' : 'rows'">
      <thead>
        <tr>
          <th>{{ compact ? '资源名称' : type ? '实例名称 / ID' : '资源名称 / ID' }}</th>
          <th>{{ compact || !type ? '产品类型' : '配置 / 系统' }}</th>
          <th v-if="!compact">{{ place }}</th>
          <th>{{ type ? '实例状态' : '状态' }}</th>
          <th>到期时间</th>
          <th>操作</th>
        </tr>
      </thead>
      <tbody>
        <tr v-for="r in rows" :key="r.id">
          <td class="cellTitle">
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
          <td v-if="compact || !type" data-label="产品类型">{{ r.productCategory || titles[r.type] }}</td>
          <td v-else data-label="配置 / 系统" :title="r.spec"><div>{{ r.spec }}<small>{{ r.image }}</small></div></td>
          <td v-if="!compact" :data-label="place">
            <div>{{ r.region }}
              <small v-if="type || r.ip" class="address">
                <span translate="no" :title="r.ip">{{ r.ip || '—' }}</span>
                <button v-if="r.ip" aria-label="复制 IP" @click="copy(r.ip)"><Glyph n="Copy" /></button>
              </small>
            </div>
          </td>
          <td class="cellState">
            <InstanceStatus :row="r"/>
          </td>
          <td data-label="到期时间" :class="{ soon: expiring(r) }">
            <div>{{ r.expires ? date(r.expires) : '—'
            }}<small v-if="!compact && r.expires">{{
              days(r) <= 0 ? '已到期' : expiring(r) ? days(r) + ' 天后到期' : r.auto ? '自动续费' : '手动续费'
            }}</small></div>
          </td>
          <td class="cellActs">
            <button class="link" @click="c.detail(r)">管理</button>
            <button v-if="!compact && c.canRenew(r)" class="link" @click="c.renew(r)">续费</button>
          </td>
        </tr>
      </tbody>
    </table>
  </div>
</template>

<style scoped>
.inventoryGrid { font-variant-numeric:tabular-nums; }
.inventoryGrid .name { max-width:100%; font-weight:600; }
.inventoryGrid td small { display:flex; align-items:center; }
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
.inventoryGrid .resourceName > div { min-width:0; }
:root[theme-mode="dark"] .inventoryGrid :deep(.instanceStatus .healthy) { color:#62dfad; }
[data-view=list].inventoryGrid { border:1px solid var(--edge); }
[data-view=list].inventoryGrid th { padding-block:11px; }
[data-view=list].inventoryGrid td { padding-block:9px; }
[data-view=list].inventoryGrid .resourceName > div { max-width:245px; }
[data-view=list].inventoryGrid td small span { overflow:hidden; text-overflow:ellipsis; }
[data-view=card].inventoryGrid td small { justify-content:flex-end; }
[data-view=card].inventoryGrid .cellTitle small { justify-content:flex-start; }
@media (max-width:650px) {
  .inventoryGrid td small button { width:26px; height:26px; color:var(--accent); }
}
</style>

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
  <div v-else class="tableWrap">
    <table class="resources" :class="{ small: compact }">
      <thead>
        <tr>
          <th
            v-for="h in compact
              ? ['资源名称', '产品类型', '状态', '到期时间']
              : !type
                ? ['资源名称 / ID', '产品类型', '地域', '状态', '到期时间']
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
                <button translate="no" class="link name" :title="r.name" @click="c.detail(r)">{{ r.name }}</button
                ><small v-if="!compact"
                  >{{ r.id }} <button aria-label="复制 ID" @click="copy(r.id)"><Glyph n="Copy" /></button
                ></small>
              </div>
            </div>
          </td>
          <td v-if="compact || !type">{{ r.productCategory || titles[r.type] }}</td>
          <template v-if="!compact">
            <td v-if="!type">{{ r.region }}</td>
            <template v-else>
              <td>{{ r.spec }}<small>{{ r.image }}</small></td>
              <td>{{ r.region }}<small>{{ r.ip || '—' }}
                <button v-if="r.ip" aria-label="复制 IP" @click="copy(r.ip)"><Glyph n="Copy" /></button>
              </small></td>
            </template>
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

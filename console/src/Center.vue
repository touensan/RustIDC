<script setup>
import { computed, ref } from 'vue'
import { useCloud } from './cloud'
import { titles, time } from './model'
const c = useCloud(),
  q = ref(''),
  reply = ref('')
const ticket = computed(() => c.db.tickets.find((t) => t.id === c.param))
const match = (...words) => words.join(' ').toLowerCase().includes(q.value.toLowerCase().trim())
const tickets = computed(() =>
  c.db.tickets.filter((t) => (!c.param || t.status !== '已关闭') && match(t.subject, t.id)),
)
const logs = computed(() => c.db.logs.filter((a) => match(a.action, a.id, a.name)))
async function send() {
  if (await c.send('补充回复', { id: c.param, text: reply.value })) reply.value = ''
}
</script>
<template>
  <div class="pageHead">
    <h1>{{ titles[c.page] || '页面不存在' }}</h1>
    <div class="grow" />
    <t-button v-if="c.page === 'tickets'" @click="c.open('提交工单')">提交工单</t-button>
    <t-button
      v-if="c.page === 'messages'"
      theme="default"
      variant="outline"
      @click="c.send('已读', {}, '已全部标为已读')"
      >全部已读</t-button
    >
  </div>
  <article v-if="c.page === 'tickets' && !ticket" class="panel">
    <div class="tabsRow">
      <button :class="{ active: !c.param }" @click="c.go('tickets')">全部工单</button
      ><button :class="{ active: c.param === 'active' }" @click="c.go('tickets/active')">
        处理中 ({{ c.activeTickets.length }})
      </button>
    </div>
    <div class="toolbar"><t-input v-model="q" placeholder="搜索工单主题或编号" clearable /></div>
    <div class="tableWrap">
      <table>
        <thead>
          <tr>
            <th>工单主题</th>
            <th>分类</th>
            <th>当前状态</th>
            <th>最后更新</th>
            <th>操作</th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="t in tickets" :key="t.id">
            <td>
              <button class="link" @click="c.go('tickets/' + t.id)">{{ t.subject }}</button
              ><small>{{ t.id }}</small>
            </td>
            <td>{{ t.category }}</td>
            <td>{{ t.status }}</td>
            <td>{{ time(t.messages.at(-1).time) }}</td>
            <td><button class="link" @click="c.go('tickets/' + t.id)">查看</button></td>
          </tr>
        </tbody>
      </table>
    </div>
    <div v-if="!tickets.length" class="empty">暂无工单</div>
  </article>
  <article v-else-if="ticket" class="panel conversation">
    <button class="link" @click="c.go('tickets')"><Glyph n="ChevronLeft" />返回工单列表</button>
    <div class="sectionHead">
      <h2>{{ ticket.subject }}</h2>
      <t-tag variant="light" theme="primary">{{ ticket.status }}</t-tag>
    </div>
    <p class="quiet">{{ ticket.id }}　{{ ticket.category }}　{{ ticket.resource }}</p>
    <div v-for="m in ticket.messages" :key="m.time" class="comment">
      <b>{{ m.staff ? '技术支持' : c.db.user }}</b
      >　<span class="quiet">{{ time(m.time) }}</span>
      <p>{{ m.text }}</p>
    </div>
    <template v-if="ticket.status !== '已关闭'">
      <t-textarea v-model="reply" :maxlength="500" placeholder="补充问题描述，请勿输入密码或密钥" />
      <div class="row">
        <t-button @click="send">提交回复</t-button
        ><button class="link" @click="c.open('关闭工单', { id: ticket.id })">关闭工单</button>
      </div>
    </template>
  </article>
  <article v-else-if="c.page === 'messages'" class="panel">
    <button
      v-for="n in c.db.notices"
      :key="n.id"
      class="settingLine"
      @click="c.readNotice(n)"
    >
      <t-tag variant="light" :theme="n.read ? 'default' : 'primary'">{{ n.kind }}</t-tag
      >{{ n.title }}
      <div class="grow" />
      <span class="quiet">{{ time(n.time) }}</span
      ><Glyph n="ChevronRight" />
    </button>
  </article>
  <article v-else-if="c.page === 'logs'" class="panel">
    <div class="toolbar">
      <t-input v-model="q" clearable placeholder="搜索操作、资源名称或 ID"
        ><template #prefix-icon><Glyph n="Search" /></template
      ></t-input>
    </div>
    <div class="tableWrap">
      <table>
        <thead>
          <tr>
            <th>操作时间</th>
            <th>操作类型</th>
            <th>资源名称</th>
            <th>关联 ID</th>
            <th>操作人</th>
            <th>结果</th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="(log, i) in logs" :key="i">
            <td>{{ time(log.time) }}</td>
            <td>{{ log.action }}</td>
            <td>{{ log.name }}</td>
            <td>{{ log.id || '—' }}</td>
            <td>{{ c.db.user }}</td>
            <td><span class="status success">成功</span></td>
          </tr>
        </tbody>
      </table>
    </div>
    <div v-if="!logs.length" class="empty">暂无相关记录</div>
  </article>
  <div class="empty" v-else><button class="link" @click="c.go()">返回首页</button></div>
</template>

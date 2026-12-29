<script setup>
import { ref, computed } from 'vue'
import { useCloud } from './cloud'
import { time } from './model'
const c = useCloud()
const type = ref('')
const ok = ref(false)
const record = computed(() => c.db.identity)
const options = [
  { type: '个人', icon: 'UserCircle', hint: '适用于以个人身份管理资源的用户。', fields: [['认证人','林**'],['证件类型','居民身份证'],['证件号码','44**************28']] },
  { type: '企业', icon: 'Building', hint: '适用于以组织名义购买及管理服务的用户。', fields: [['企业名称',c.db.company],['统一社会信用代码','91**************0X'],['经办人','林**']] },
]
const fields = computed(() => options.find(o => o.type === (type.value || record.value?.type))?.fields)
function select(mode) { type.value = mode; ok.value = false }
async function verify() {
  if (await c.send('模拟认证',{type:type.value,confirmed:ok.value},'模拟认证已完成')) select('')
}
</script>
<template>
  <article class="panel identity">
    <div class="sectionHead"><h2>实名认证</h2>
      <span class="quiet" v-if="c.sandbox">演示流程 · 仅使用预置样例</span>
    </div>
    <template v-if="!record && !type">
      <p>请选择要认证的主体类型。个人认证完成后可升级为企业认证。</p>
      <div class="idOptions">
        <section v-for="opt in options" :key="opt.type">
          <Glyph :n="opt.icon" /><h2>{{ opt.type }}认证</h2>
          <p>{{ opt.hint }}</p>
          <dl><div v-for="[key] in opt.fields" :key="key"><Glyph n="Check" />{{ key }}</div></dl>
          <t-button theme="primary" variant="outline" @click="select(opt.type)">开始{{ opt.type }}认证</t-button>
        </section>
      </div>
    </template>
    <template v-else>
      <h3>{{ type ? '确认' + type + '认证资料' : record.type + '认证已通过' }}</h3>
      <div class="facts">
        <div v-for="[k,v] in fields" :key="k"><label>{{ k }}</label><span>{{ v }}</span></div>
        <template v-if="!type">
          <div><label>认证编号</label><span>{{ record.serial }}</span></div>
          <div><label>认证时间</label><span>{{ time(record.verified) }}</span></div>
        </template>
      </div>
      <template v-if="type">
        <t-checkbox v-model="ok">我已核对上面的演示资料</t-checkbox>
        <div class="row"><t-button theme="primary" @click="verify" :disabled="!ok" :loading="c.busy">提交模拟认证</t-button>
          <button @click="select('')">返回</button></div>
      </template>
      <div class="row" v-else>
        <t-button v-if="record.type === '个人'" @click="select('企业')">升级企业认证</t-button>
        <button class="link" @click="c.go('account')">返回我的主页</button>
      </div>
    </template>
    <p class="quiet">本页不采集真实身份信息，不连接核验机构，结果仅用于演示。</p>
  </article>
</template>

<script setup>
import UserAvatar from './UserAvatar.vue'
import { cropAvatar, resolveAvatar } from './avatars'
import { api } from './api'
import ChangeEmail from './ChangeEmail.vue'
import QqSettings from './QqSettings.vue'
import { newPasswordError, passwordHint } from './password'
import { computed, reactive, ref, watch } from 'vue'
import { useCloud, copy } from './cloud'
import { date, time, money, orderStatus, monthlyExpenses, expenseGroups } from './model'
import AlipayIdentity from './AlipayIdentity.vue'
import Finance from './Finance.vue'

defineEmits(['logout'])
const c = useCloud()
const avatarSource=computed(()=>resolveAvatar(c.db.avatar,c.avatarSeed,c.db.email))
const accountNo=computed(()=>String(c.db.accountNo??c.db.account).replace(/^U(?=\d+$)/,''))
const tabs = [
  ['account','我的主页','UserCircle'], ['finance/flows','我的钱包','Wallet'], ['finance/flows/month','月度账单','ChartLine'],
  ['finance','我的订单','FilePaste'], ...(!c.db.visitor ? [['account/identity','实名认证','Secured']] : []), ['account/settings','账户设置','Setting'],
]
const active = c.page === 'finance'
  ? c.param === 'flows' ? c.tab === 'month' ? 'finance/flows/month' : 'finance/flows' : 'finance'
  : c.param ? 'account/' + c.param : 'account'
const profile=ref(null)
if(active==='account' && !c.db.visitor && !c.sandbox){
  api('/promotion').then(data=>profile.value=data.profile).catch(()=>{})
}
const activeTitle = tabs.find(([page]) => page === active)?.[1]
const expenses = computed(() => monthlyExpenses(c.db.flows, c.updated))
const month = computed(() => expenses.value.reduce((sum,f) => sum - f.amount, 0))
const groups = computed(() => expenseGroups(expenses.value, c.db.orders))
const dueAmount = computed(() => c.pending.reduce((sum,o) => sum + o.amount,0))
const settings = reactive({ user:c.db.user, username:c.db.username||'', phone:c.db.phone||'' })
const hidden = ref(false)
async function save() {
  if(props.readOnly)return
  if (await c.send('更新账户',settings,'账户设置已更新')) Object.assign(settings,{user:c.db.user,username:c.db.username||'',phone:c.db.phone||''})
}
const security = active==='account/settings' && !c.db.visitor && !c.sandbox
const props=defineProps({readOnly:Boolean})
const picker=ref(), avatarBusy=ref(false), avatarError=ref('')
async function saveAvatar(file){
  if(!security || props.readOnly || avatarBusy.value)return
  avatarBusy.value=true
  avatarError.value=''
  try{
    const body=file ? await cropAvatar(file) : undefined
    if(props.readOnly)return
    const {avatar}=await api('/me/avatar',body,file?'POST':'DELETE')
    c.db.avatar=avatar
  }catch(e){avatarError.value=e.message}
  finally{avatarBusy.value=false}
}
function selectAvatar(event){
  const file=event.target.files?.[0]
  event.target.value=''
  if(file)saveAvatar(file)
}
const passwordOpen=ref(false)
const verified=ref(null), code=ref(''), sessions=ref(null)
const currentPassword=ref(''), newPassword=ref(''), repeat=ref('')
const pending=ref(''), feedback=ref(''), failure=ref(''), sessionError=ref(''), emailError=ref('')
async function loadSessions(){
  sessions.value=null
  sessionError.value=''
  try { sessions.value=(await api('/me/sessions')).sessions }
  catch(e){ sessionError.value=e.message }
}
async function loadVerification(){
  const address=c.db.email
  verified.value=null
  code.value=emailError.value=''
  try {
    const {user}=await api('/auth/state')
    if(address===c.db.email){
      verified.value=!!user?.emailVerified
      if(user?.avatar && !c.db.avatar)c.db.avatar=user.avatar
    }
  } catch(e){ if(address===c.db.email) emailError.value=e.message }
}
if(security){
  watch(()=>c.db.email,loadVerification,{immediate:true})
  loadSessions()
}
async function securityAction(kind,session){
  if(props.readOnly||pending.value)return
  pending.value=kind
  feedback.value=failure.value=''
  try{
    if(kind==='send'){
      const {sent}=await api('/me/email-verify/send',{})
      if(!sent)throw Error('邮件未发送，请稍后重试或联系管理员')
      feedback.value='验证邮件已发送，请在 10 分钟内输入验证码。'
    }else if(kind==='verify'){
      if(!/^[0-9]{6}$/.test(code.value))throw Error('请输入 6 位邮箱验证码')
      const address=c.db.email
      await api('/me/email-verify/confirm',{code:code.value})
      if(address!==c.db.email)return
      verified.value=true
      code.value=''
      feedback.value='邮箱已验证。'
    }else if(kind==='password'){
      const invalid=newPasswordError(newPassword.value)
      if(invalid)throw Error(invalid)
      if(repeat.value!==newPassword.value)throw Error('两次输入的新密码不一致')
      await api('/me/password',{currentPassword:currentPassword.value,newPassword:newPassword.value})
      currentPassword.value=newPassword.value=repeat.value=''
      feedback.value='密码已修改，其他设备已退出登录。'
      await loadSessions()
    }else{
      await api('/me/sessions/revoke',session?{sessionId:session.sessionId}:{others:true})
      feedback.value=session?'该设备已下线。':'其他设备已全部退出登录。'
      await loadSessions()
    }
  }catch(e){failure.value=e.message}
  finally{pending.value=''}
}
</script>
<template>
  <main class="personal">
    <header class="accountHead">
      <h1>{{ activeTitle }}</h1>
      <nav class="accountNav" aria-label="账户导航">
        <button v-for="[page,title,icon] in tabs" :key="page" :class="{ active: active === page }"
          :aria-current="active === page ? 'page' : null" @click="c.go(page)"><Glyph :n="icon"/><span>{{ title }}</span></button>
      </nav>
    </header>
    <section v-if="active==='account'" class="panel profileBar">
      <div class="profileTop">
        <UserAvatar :avatar="c.db.avatar" :seed="c.avatarSeed" :email="c.db.email" size="44px"/>
        <div class="profileUser">
          <h1><span translate="no">{{ c.db.user }}</span> <t-tag v-if="profile?.tierCode && profile.tierCode!=='promoter' && profile.status==='active'" variant="light" theme="primary">{{profile.tierName || profile.tierCode}}</t-tag>
            <small v-else>普通用户</small></h1>
          <div class="accountMeta">
            <button aria-label="复制账号 ID" @click="copy(accountNo)">ID <b translate="no">{{ accountNo }}</b> <Glyph n="Copy" /></button>
            <button v-if="!c.db.visitor && !c.sandbox" class="link" @click="c.go('promotion')">进入推广中心 <Glyph n="ChevronRight"/></button>
            <span v-if="c.db.points!=null">可用积分 <b>{{c.db.points}}</b></span>
          </div>
        </div>
        <button class="profileExit" :disabled="c.busy" @click="$emit('logout')">退出登录</button>
      </div>
    </section>
    <div v-if="active === 'account'" class="accountGrid">
      <div>
        <article class="panel">
          <div class="sectionHead">
            <h2>我的钱包</h2>
            <button class="link" @click="c.go('finance/flows')">收支明细 <Glyph n="ChevronRight" /></button>
          </div>
          <div class="accountFigures">
            <div>
              <span>可用余额（元）<button class="eye" aria-label="隐藏或显示余额" @click="hidden = !hidden"><Glyph :n="hidden?'BrowseOff':'Browse'" /></button></span>
              <strong>{{ hidden ? '••••••' : money(c.db.balance) }}</strong>
              <t-button @click="c.db.visitor?c.open('账户充值'):c.go('finance/flows')">账户充值</t-button>
            </div>
            <div>
              <span>本月消费（元）</span>
              <strong>{{ money(month) }}</strong>
              <button class="link" @click="c.go('finance/flows/month')">查看账单 <Glyph n="ChevronRight" /></button>
            </div>
            <div>
              <span>待付金额（元）</span>
              <strong>{{ money(dueAmount) }}</strong>
              <button class="link" @click="c.go('finance/pending')">待支付 ({{ c.pending.length }}) <Glyph n="ChevronRight" /></button>
            </div>
          </div>
        </article>
        <article class="panel">
          <div class="sectionHead"><h2>最近订单</h2><button class="link" @click="c.go('finance')">全部订单 <Glyph n="ChevronRight" /></button></div>
          <button class="recentLine" v-for="order in c.orderHistory.slice(0,5)" :key="order.id" @click="c.viewOrder(order)">
            <span class="truncate">{{ order.name }}<small>{{ order.kind }} · {{ order.id.slice(-8) }}</small></span>
            <time>{{ time(order.created) }}</time><b>¥{{ money(order.amount) }}</b>
            <span :class="['status',order.status === '已支付' ? 'success' : order.status === '待支付' ? 'warning' : '']">{{order.recharge&&order.payAllowed?'继续支付':orderStatus(order.status)}}</span>
            <Glyph n="ChevronRight" />
          </button>
          <p v-if="!c.orderHistory.length" class="empty">还没有订单</p>
        </article>
      </div>
      <div>
        <article class="panel">
          <div class="sectionHead"><h2>账户资料</h2><button class="link" @click="c.go('account/settings')">编辑资料</button></div>
          <dl class="profileFacts">
            <div><dt>邮箱</dt><dd>{{ c.db.email }}</dd></div>
            <div><dt>账号类型</dt><dd>{{ c.db.role }}</dd></div>
            <div><dt>冻结金额</dt><dd>{{ hidden ? '••••••' : '¥' + money(c.db.frozen) }}</dd></div>
          </dl>
        </article>
        <article class="panel">
          <div class="sectionHead"><h2>本月消费分布</h2><span class="quiet">{{ date(c.updated).slice(0,7) }}</span></div>
          <div class="categoryList">
            <button v-for="group in groups" :key="group.name" @click="c.go('finance/flows/month')">
              <span>{{ group.name }}</span><b>¥{{ money(group.value) }}</b>
              <t-progress :percentage="group.value / month * 100" :label="false" :stroke-width="5" />
            </button>
            <p v-if="!groups.length">本月还没有消费</p>
          </div>
        </article>
      </div>
    </div>
    <template v-else-if="active === 'account/identity' && !c.db.visitor">
      <AlipayIdentity :read-only="readOnly" :sandbox="!!c.sandbox"/>
    </template>
    <Finance v-else-if="c.page === 'finance'" :orders="active === 'finance'" :billing="active === 'finance/flows/month'" />
    <div v-else class="settingsLayout">
      <section class="profileBindings">
        <aside class="panel profileCard">
          <header>
            <UserAvatar :avatar="c.db.avatar" :seed="c.avatarSeed" :email="c.db.email" size="72px"/>
            <div class="profileName"><h2 translate="no">{{c.db.user}}</h2>
            <button class="link" aria-label="复制账号 ID" @click="copy(accountNo)">ID {{accountNo}} <Glyph n="Copy"/></button></div>
            <span>{{c.db.role}}</span>
            <small class="avatarSource" v-if="avatarSource.kind==='custom'">自定义头像</small>
            <small class="avatarSource" v-else-if="avatarSource.presetId && avatarSource.kind!=='qq'">默认头像 <b translate="no">#{{avatarSource.presetId}}</b></small>
            <template v-if="security">
              <div class="avatarActions">
                <input ref="picker" hidden type="file" accept="image/png,image/jpeg,image/webp" :disabled="readOnly||avatarBusy" @change="selectAvatar"/>
                <t-button variant="outline" :loading="avatarBusy" :disabled="readOnly||avatarBusy" @click="picker.click()"><template #icon><Glyph n="Edit"/></template>更换头像</t-button>
                <t-button v-if="c.db.avatar?.hasCustom || avatarSource.kind==='custom'" theme="default" variant="outline" :disabled="readOnly||avatarBusy" @click="saveAvatar()">恢复默认</t-button>
              </div>
              <small v-if="readOnly" class="avatarSource">代登录期间账户设置只读</small>
              <small v-else-if="avatarError" role="alert" class="avatarSource">{{avatarError}}</small>
            </template>
          </header>
          <dl>
            <div><dt>邮箱</dt><dd :translate="c.db.email?'no':undefined">{{c.db.email||'未设置'}}</dd></div>
            <div v-if="!c.db.visitor"><dt>手机</dt><dd>{{c.db.phone||'未设置'}}</dd></div>
            <div v-if="c.db.points!=null"><dt>可用积分</dt><dd>{{c.db.points}}</dd></div>
          </dl>
          <button v-if="!c.db.visitor" class="verifyRow" @click="c.go('account/identity')"><Glyph n="Secured"/>实名认证 <Glyph n="ChevronRight"/></button>
        </aside>
        <template v-if="!c.db.visitor && !readOnly"><ChangeEmail/><QqSettings :result="c.tab" /></template>
      </section>
      <section class="profileEditor">
        <form class="panel profileEdit" @submit.prevent="save">
          <div class="sectionHead"><Glyph n="UserCircle"/><h2>个人资料</h2></div>
          <label>用户昵称<t-input :disabled="readOnly" v-model="settings.user" :maxlength="32" placeholder="输入昵称" /><small>用于页面展示，可与登录名不同</small></label>
          <template v-if="!c.db.visitor">
            <label>用户名<t-input :disabled="readOnly" v-model="settings.username" :maxlength="32" autocomplete="username" placeholder="设置登录名" /><small>3 至 32 位，可使用字母、数字、点、横线和下划线</small></label>
            <label>手机号（选填）<t-input :disabled="readOnly" v-model="settings.phone" type="tel" autocomplete="tel" :maxlength="21" placeholder="仅用于联系"/></label>
          </template>
          <footer><t-button type="submit" :disabled="readOnly||!settings.user.trim()||c.busy" :loading="c.busy"><template #icon><Glyph n="Check"/></template>保存修改</t-button>
          <small v-if="c.db.visitor">体验修改仅在当前标签页有效</small></footer>
        </form>
        <article v-if="security" class="panel profileEdit security">
          <div class="sectionHead"><Glyph n="Secured"/><h2>账户安全与登录会话</h2></div>
          <div class="securityRow">
            <div><b>邮箱验证</b><small translate="no">{{c.db.email}}</small></div>
            <span v-if="verified!==null" class="badge" :class="{mint:verified}">{{verified?'已验证':'未验证'}}</span>
            <span v-else-if="emailError" role="alert">{{emailError}} <button class="link" @click="loadVerification">重试</button></span>
            <small v-else>正在读取…</small>
          </div>
          <form v-if="verified===false && !readOnly" class="securityRow" @submit.prevent="securityAction('verify')">
            <input v-model.trim="code" aria-label="邮箱验证码" placeholder="6 位邮箱验证码" autocomplete="one-time-code" inputmode="numeric" maxlength="6" required>
            <button type="button" class="securityAction" :disabled="readOnly || !!pending" @click="securityAction('send')">发送验证邮件</button>
            <t-button type="submit" :disabled="readOnly || !!pending">确认验证</t-button>
          </form>
          <div class="securityRow securitySection">
            <div><b>登录密码</b><small>定期修改密码可提升账户安全</small></div>
            <button class="securityAction" :disabled="readOnly" :aria-expanded="passwordOpen" aria-controls="passwordPanel" @click="passwordOpen=!passwordOpen">{{passwordOpen?'收起':'修改密码'}}</button>
          </div>
          <Transition name="fold">
           <div v-show="passwordOpen && !readOnly" id="passwordPanel" class="foldPanel" :inert="!passwordOpen">
            <div>
            <form class="passwordFields" aria-label="自助修改密码" @submit.prevent="securityAction('password')">
              <label>当前密码<input v-model="currentPassword" type="password" autocomplete="current-password" required></label>
              <label>新密码<input v-model="newPassword" type="password" autocomplete="new-password" :placeholder="passwordHint" required></label>
              <label>确认新密码<input v-model="repeat" type="password" autocomplete="new-password" required></label>
              <footer><t-button type="submit" :disabled="readOnly || !!pending">修改密码</t-button><small>修改后其他设备将退出登录</small></footer>
            </form>
            </div>
           </div>
          </Transition>
          <p v-if="failure" role="alert">{{failure}}</p>
          <p v-else-if="feedback" role="status">{{feedback}}</p>
          <div class="securityRow securitySection">
            <b>在线登录设备与会话</b>
            <button class="securityAction" :disabled="readOnly || !!pending || !sessions?.some(item=>!item.current)" @click="securityAction('others')">退出其他全部设备</button>
          </div>
          <p v-if="sessionError" role="alert">{{sessionError}} <button class="link" @click="loadSessions">重试</button></p>
          <small v-else-if="!sessions">正在读取会话…</small>
          <small v-else-if="!sessions.length">暂无在线设备</small>
          <div v-for="item in sessions" :key="item.sessionId" class="device">
            <div class="securityRow"><b :translate="item.ip ? 'no' : undefined">{{item.ip||'未知 IP'}}</b>
              <span v-if="item.current" class="badge mint">当前设备</span>
              <button v-else class="securityAction" :disabled="readOnly || !!pending" @click="securityAction('revoke',item)">下线</button>
            </div>
            <small :translate="item.userAgent ? 'no' : undefined">{{item.userAgent||'未知设备'}}</small>
            <small class="deviceTimes"><span>登录时间 {{time(item.created)}}</span><span>最近活跃 {{time(item.lastSeen)}}</span></small>
          </div>
        </article>
      </section>
    </div>
  </main>
</template>

<style scoped>
.security,.passwordFields{grid-template-columns:minmax(0,1fr);overflow-wrap:anywhere;min-width:0}
.securityRow{display:flex;align-items:center;justify-content:space-between;gap:8px}
.securityRow small{display:block;margin-top:3px}
.securityRow .badge,.securityAction{flex:none}
.securitySection{padding-top:16px;border-top:1px solid var(--edge)}
.securityAction{background:var(--surface);color:var(--ink);border:1px solid var(--stroke);border-radius:8px;padding:0 12px;min-height:36px;font-size:13px;font-weight:500}
.securityAction:enabled:hover{border-color:var(--mint-link);color:var(--mint-link)}
.securityAction:disabled{color:var(--mute);cursor:default}
form.securityRow{display:grid;grid-template-columns:minmax(0,1fr) auto auto}
form.securityRow>*{height:42px}
#passwordPanel{margin-top:-14px}
@media(max-width:559px){
  form.securityRow{grid-template-columns:repeat(2,minmax(0,1fr))}
  form.securityRow input{grid-column:1/-1}
  .securityAction{padding-inline:9px;min-height:40px}
}
.security input{min-width:0;width:100%;box-sizing:border-box;padding:9px 12px;border:1px solid var(--edge);background:var(--surface);color:var(--ink);border-radius:8px;font-size:16px}
.passwordFields,.device{display:grid;gap:12px;padding-top:14px}
.device{grid-template-columns:minmax(0,1fr);gap:5px;border:1px solid var(--edge);background:var(--soft);border-radius:10px;padding:12px 14px}
.deviceTimes{display:flex;flex-wrap:wrap;column-gap:8px}
.deviceTimes span+span::before{content:"· ";margin-right:4px}
@media(max-width:559px){.deviceTimes{display:grid}.deviceTimes span+span::before{content:none}}
.device .securityRow{justify-content:flex-start}
.device .securityAction{margin-left:auto}
.badge{padding:3px 9px;border-radius:20px;font-size:12px;color:var(--sub);background:var(--soft)}
.mint,.security [role=status]{color:var(--mint-link)}
.badge.mint{background:color-mix(in srgb,var(--mint) 14%,var(--surface))}
.security [role=alert]{color:#d54941}
:global(:root[theme-mode="dark"] .personal .security [role=alert]){color:#f87171}
</style>

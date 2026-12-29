<script setup>
import { useCloud } from './cloud'
defineProps({ title: String, back: String, step: Number })
const c = useCloud()
</script>
<template>
  <div class="shopHead">
    <button class="ico" aria-label="返回" @click="c.go(back)"><Glyph n="ArrowLeft" /></button>
    <h1>{{ title }}</h1>
    <div class="steps" aria-label="购买进度" v-if="step">
      <span v-for="(label, i) of ['选择配置', '确认订单', '支付开通']" :key="label"
        :class="{ current: step === i + 1, done: step > i + 1 }" :aria-current="step === i + 1 ? 'step' : null">
        <b><Glyph v-if="step > i + 1" n="Check" /><template v-else>{{ i + 1 }}</template></b>{{ label }}
      </span>
    </div>
    <div class="grow" />
    <button class="link" v-if="c.page !== 'cart'" @click="c.go('cart')">购物车 ({{ c.cartCount }})</button>
    <button class="link" v-else @click="c.go('catalog')"><Glyph n="Add" />继续选购</button>
  </div>
</template>

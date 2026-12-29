<script setup>
import { ref, watch, computed } from 'vue'
const props = defineProps({ value: Number, disabled: Boolean, stock: Number })
const limit=computed(()=>Math.min(10,props.stock ?? 10))
const emit = defineEmits(['change'])
const draft = ref(props.value)
watch(() => props.value, v => { draft.value = v })
function commit(value) {
  if (props.disabled || limit.value<1) return
  const count = Math.min(limit.value, Math.max(1, Math.round(Number(value) || 1)))
  draft.value = props.value
  if (count !== props.value) emit('change', count)
}
</script>
<template>
  <span class="quantity">
    <button :disabled="disabled || value <= 1" aria-label="减少数量" @click="commit(value - 1)"><Glyph n="Minus" /></button>
    <input type="number" inputmode="numeric" min="1" :max="limit" aria-label="购买数量" v-model="draft"
      :disabled="disabled" @change="commit(draft)" @keydown.enter="$event.target.blur()" />
    <button :disabled="disabled || value >= limit" aria-label="增加数量" @click="commit(value + 1)"><Glyph n="Add" /></button>
  </span>
</template>

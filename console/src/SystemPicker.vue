<script setup>
import SystemMark from './SystemMark.vue'
import ChoiceMenu from './ChoiceMenu.vue'
const model=defineModel({type:String})
defineProps({choices:Array})
</script>
<template>
  <ChoiceMenu kind="systems" v-model="model" :choices="choices" label="系统镜像" search="搜索系统或版本" v-slot="{item}">
    <SystemMark :name="item.label"/>{{item.label}}
  </ChoiceMenu>
</template>

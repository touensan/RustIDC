<script setup>
import {ref} from 'vue'
import InstancePanel from './InstancePanel.vue'
defineProps({row:Object,users:Map,preview:Boolean,initial:String})
const emit=defineEmits(['close','saved'])
const busy=ref(false)
</script>
<template>
  <t-dialog visible header="实例管理" width="min(1040px,96vw)" placement="center" dialog-class-name="managementDialog instanceFrame" :footer="false" :close-btn="!busy" :close-on-overlay-click="false" @close="!busy&&emit('close')">
    <InstancePanel :initial="initial" :row="row" :users="users" :preview="preview" @busy="busy=$event" @saved="emit('saved',$event)"/>
  </t-dialog>
</template>

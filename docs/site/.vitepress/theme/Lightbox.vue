<script setup lang="ts">
import { ref,onMounted,onUnmounted } from 'vue'
const box=ref<HTMLDialogElement>(), src=ref(''),alt=ref('')
const selector='.manual-text img,.album img,.zoomable'
function show(e:Event){
  const node=e.target
  if(!(node instanceof HTMLImageElement)||!node.matches(selector)||node.closest('a'))return
  src.value=node.currentSrc
  alt.value=node.alt
  box.value?.showModal()
}
onMounted(()=>document.addEventListener('click',show))
onUnmounted(()=>document.removeEventListener('click',show))
</script>
<template>
  <dialog class="lightbox" ref="box" aria-label="图片预览" @click="box?.close()">
    <button aria-label="关闭">×</button>
    <img v-if="src" :src="src" :alt="alt">
  </dialog>
</template>

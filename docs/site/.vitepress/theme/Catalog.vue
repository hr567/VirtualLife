<script setup lang="ts">
import {ref,computed,onMounted,watch} from 'vue'
import {list,picture,url} from './gallery'
const group=ref(''),q=ref(''),state=ref('')
const groups=Array.from(new Set(list.map(x=>x.group)))
const states=['有八视图','待生成','生成中','待验收','需重做','已验收','已发布']
const matches=computed(()=>list.filter(x=>
  (state.value==='有八视图'?!!x.images:(!state.value||x.state===state.value))&&(!group.value||x.group===group.value)&&
  [x.name,x.id,x.group,x.description].join(' ').toLowerCase().includes(q.value.toLowerCase().trim())))
onMounted(()=>{
  const params=new URLSearchParams(location.search)
  q.value=params.get('q')||''
  if(groups.includes(params.get('group')||''))group.value=params.get('group')!
  if(states.includes(params.get('state')||''))state.value=params.get('state')!
  watch([q,group,state],()=>{
    const params=new URLSearchParams()
    if(q.value)params.set('q',q.value)
    if(group.value)params.set('group',group.value)
    if(state.value)params.set('state',state.value)
    history.replaceState(history.state,'',location.pathname+(params.size?'?'+params:''))
  })
})
</script>
<template>
<main class="wrap">
  <h1>AI 资源图鉴</h1>
  <p class="sub">{{list.length}} 项独立资源 · 已有 {{list.filter(x=>x.images).length}} 套八视图 · {{list.filter(x=>x.state==='已发布').length}} 个原图包可下载。待生成条目展示可用的原版素材或项目参考图。</p>
  <div class="filterbar">
    <input v-model="q" aria-label="查找资源" type="search" placeholder="搜索名称、编号或说明">
    <select v-model="state" aria-label="制作状态"><option value="">全部状态</option><option v-for="s in states" :key="s">{{s}}</option></select>
  </div>
  <div class="chips">
    <button v-for="g in ['',...groups]" :key="g" @click="group=g" :aria-pressed="group===g">{{g||'全部'}}</button>
  </div>
  <p class="total" aria-live="polite">{{matches.length}} 项资源</p>
  <button v-if="!matches.length" class="reset" @click="q=group=state=''">没有匹配结果，清空筛选</button>
  <div class="grid">
    <a v-for="x in matches" :key="x.id" class="entry" :href="url(x)">
      <div :class="['art',{'retro':!x.images}]">
        <img v-if="picture(x)" :src="picture(x)" alt="" loading="lazy">
        <span v-else>暂无参考图</span>
      </div>
      <div class="label"><h3>{{x.name}}</h3><div>{{x.id}} <small :class="{done:x.state==='已发布'}">{{x.state}}</small></div></div>
    </a>
  </div>
</main>
</template>

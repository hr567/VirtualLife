<script setup lang="ts">
import { ref,computed,watch } from 'vue'
import { withBase } from 'vitepress'
import {list,angles,url,picture,download} from './gallery'
const props=defineProps<{asset:string}>()
const index=computed(()=>list.findIndex(s=>s.id===props.asset))
const x=computed(()=>list[index.value])
const angle=ref('front')
watch(x,()=>angle.value='front')
const view=computed(()=>x.value.images?.views[angle.value])
</script>
<template>
<main class="wrap">
  <a class="backlink" :href="withBase('/gallery/')">← AI 图鉴</a>　/　{{x.group}}
  <div class="detail">
    <div v-if="x.images" class="viewer">
      <img :src="picture(x,angle)" class="zoomable" :alt="x.name+' · '+angles[angle]">
      <div class="chips">
        <button v-for="(label,k) in angles" :key="k" :aria-pressed="angle===k" @click="angle=String(k)">{{label}}</button>
      </div>
    </div>
    <section>
      <h1>{{x.name}}</h1>
      <p class="sub">{{x.id}}　·　{{x.state}}</p>
      <p>{{x.description}}</p>
      <p v-if="x.note">{{x.note}}</p>
      <template v-if="x.images">
        <h2>AI 设定图</h2>
        <p>由 Codex 内置图像模型生成。左右按物体自身朝向标记。图像用于造型参考，局部结构可能有差异。</p>
        <p aria-live="polite">{{angles[angle]}} <span v-if="view">· 原图 {{view.width}} × {{view.height}} PNG</span></p>
        <a class="preview-link" :href="picture(x,angle)" :download="x.id+'-'+angle+'.webp'">保存当前预览图 · WebP ↓</a>
        <p v-if="x.state==='已验收'">整套原图包待上传至 GitHub Releases。</p>
        <template v-if="x.state==='已发布'">
          <a class="download" :href="download(x)">下载八视图原图包 · {{(x.images.bytes/1048576).toFixed(1)}} MB ↓</a>
          <details><summary>SHA-256 校验值</summary><code>{{x.images.sha256}}</code></details>
        </template>
      </template>
      <h2>{{x.referenceKind||'参考来源'}}</h2>
      <img class="zoomable original" v-if="x.reference" :src="withBase('/'+x.reference)" :alt="x.name+' 参考图'">
      <code>{{x.source}}</code>
    </section>
  </div>
  <div class="siblings"><a v-if="index" :href="url(list[index-1])">← {{list[index-1].name}}</a><a v-if="index+1<list.length" :href="url(list[index+1])">{{list[index+1].name}} →</a></div>
</main>
</template>

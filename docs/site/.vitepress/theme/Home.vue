<script setup lang="ts">
import { withBase } from 'vitepress'
import { list, picture, url } from './gallery'
const cards=[
  ['sysinfo','安装与运行','游戏的系统要求、安装步骤与启动方式。'],
  ['operator','操作介绍','创建角色，认识主界面和各项参数。'],
  ['gametools','道具说明','各类道具的效果、使用方法与获取方式。'],
  ['art1','人物职业','职业的技能、薪金和转职条件。'],
  ['temp25','地图格','棋盘上各类地图格的用途和事件。'],
  ['temp1','神祇','认识五位神祇，了解他们带来的变化。'],
  ['temp2','小游戏','六款小游戏的玩法与操作技巧。'],
  ['temp4','战斗','卡片组合、战斗规则与最终之战。']
]
const featured=list.filter(x=>x.images).slice(0,6)
</script>
<template>
<main class="home-wrap">
  <div class="hero">
    <div>
      <h1>虚拟人生</h1>
      <p>收录《虚拟人生》原版游戏说明书，<br>带你重温人物、道具与场景，探索 AI 八视图。</p>
      <div class="actions">
        <a class="primary" :href="withBase('/guide/')"><svg width="24" height="24" fill="none" stroke="currentColor" stroke-width="1.7" viewBox="0 0 24 24"><path d="M12 6q-5-4-10-1v15q5-3 10 0 5-3 10 0V5q-5-3-10 1v14"/></svg>阅读说明书</a>
        <a :href="withBase('/gallery/')">浏览图鉴 <span>→</span></a>
      </div>
    </div>
  </div>
  <div class="section-heading"><h2>说明书目录</h2><a :href="withBase('/guide/')">全部章节 →</a></div>
  <div class="chapters">
    <a v-for="([id,name,desc],i) in cards" :key="id" :href="withBase('/guide/'+id+'.html')">
      <span class="tilepic" :style="{backgroundPosition:(i%4*100/3)+'% '+(i>3?100:0)+'%'}"></span>
      <div><h3>{{name}}</h3><p>{{desc}}</p></div>
    </a>
  </div>
  <div class="section-heading"><h2>AI 八视图</h2><a :href="withBase('/gallery/')">全部资源 →</a></div>
  <div class="highlights">
    <a v-for="x in featured" :key="x.id" :href="url(x)"><img :src="picture(x)" :alt="x.name" loading="lazy"><h3>{{x.name}}</h3></a>
  </div>
  <div class="quicklinks"><a :href="withBase('/archive/help.html')">游戏内帮助</a><a :href="withBase('/archive/images.html')">原版图片资料</a><a :href="withBase('/artwork/')">美术档案</a><a href="https://virtual-life.app/" target="_blank" rel="noopener">进入游戏 ↗</a></div>
</main>
</template>

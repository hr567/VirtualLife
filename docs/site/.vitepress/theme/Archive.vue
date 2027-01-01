<script setup lang="ts">
import {withBase} from 'vitepress'
const works=[
  ['角色样板 · m27','早期男学生设定、四视图与建模对照。对照图由 Blender 渲染，展示 Blender 样板与混元 3.6 静态模型。',[
    ['m27-concept','角色设定'],['m27-original','早期四视图'],['m27-pair','同角度建模对照'],['m27-eight','模型细节对照']
  ]],
  ['游戏与场景','项目保留的早期场景美术，包含校园、地图与小游戏。',[
    ['menu','主菜单'],['park','公园'],['campus','校园与城市'],['journey','旅行地图'],['boards','小游戏'],['stages','战斗与舞台'],['places','生活场所'],['arenas','竞技场']
  ]],
  ['事件与结局','按场景主题整理的 AI 背景图集。',[
    ['seasons','季节'],['neighborhood','街坊'],['city','城市'],['voyages','远行'],['spotlights','聚光灯'],['workplaces','工作场所']
  ]],
  ['文档插画','为本手册制作的首页插图和章节图标。',[
    ['campus-life','校园与棋盘'],['chapters','章节图标']
  ]]
] as const
</script>
<template>
<main class="wrap">
  <h1>美术档案</h1>
  <p class="sub">收录游戏开发过程中的设定稿、图集与模型对照。点击图片可放大。</p>
  <section v-for="[title,description,items] in works" :key="title" class="showcase">
    <h2>{{title}}</h2><p>{{description}}</p>
    <div class="artwork">
      <figure v-for="[key,label] in items" :key="key">
        <img class="zoomable" loading="lazy" :src="withBase('/images/'+key+'.webp')" :alt="label">
        <figcaption>{{label}}</figcaption>
      </figure>
    </div>
  </section>
  <section class="showcase">
    <h2>八视图与原图下载</h2>
    <p>图鉴采用正、后、左、右、顶、底和左右前方 45° 八个视角。左右按物体自身朝向判断。单张图片按生成时的原始像素保存，目标尺寸为 2048 × 2048。详情页显示实际尺寸。</p>
    <p>图像采用白色背景与柔和光照，人物使用 A 字站姿。各方向独立生成，可用于造型研究。下载包包含独立 PNG、汇总图和元数据。网页版提供压缩预览。</p>
    <a class="download" :href="withBase('/gallery/')">进入资源图鉴 →</a>
  </section>
</main>
</template>

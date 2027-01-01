import { defineConfig } from 'vitepress'
import chapters from '../data/chapters.json'
import inventory from '../data/inventory.json'

const byId = new Map(inventory.map(x=>[x.id,x]))
// The default tokenizer treats uninterrupted Chinese sentences as a single word.
// Expand short search terms in the build index only. Keep the visible text verbatim.
function searchSections(file:string,html:string) {
  const key=file.replace(/\\/g,'/').split('/').pop()!.replace(/\.md$/,'')
  const x=byId.get(key)
  const title=html.match(/<h1[^>]*>([^<]+)/)?.[1]?.trim()
  const section=file.split(/[\\/]/).at(-2)!
  const labels:Record<string,string>={gallery:'AI 资源图鉴',artwork:'美术档案',site:'虚拟人生'}
  const titles=x?['AI 图鉴',x.group,x.name+' · '+x.id]:[title||labels[section]||key]
  const content=x?[x.name,x.group,x.id,x.description].join(' '):html.replace(/<[^>]*>/g,' ')
  const terms=new Set<string>()
  for(const [word] of [...titles,content].join(' ').matchAll(/[\p{Script=Han}]+/gu)){
    for(let i=0;i<word.length;i++)terms.add(word.slice(i,i+6))
  }
  return [{titles,text:content+' '+[...terms].join(' ')}]
}

const side = Object.entries(chapters).map(([text,group])=>({
  text,collapsed:false,
  items:Object.entries(group).map(([id,text])=>({text,link:'/guide/'+(id==='index'?'contents':id)}))
}))
side.push({text:'原版资料',collapsed:false,items:[
  {text:'游戏内帮助',link:'/archive/help'},
  {text:'原版图片资料',link:'/archive/images'}
]})

export default defineConfig({
  lang:'zh-CN',title:'虚拟人生',description:'1999 年《虚拟人生》游戏说明书、原版资料与 AI 八视图图鉴。',
  base:'/VirtualLife/',lastUpdated:false,cleanUrls:false,
  head:[['link',{rel:'icon',href:'/VirtualLife/images/die.svg'}]],
  themeConfig:{
    logo:'/images/die.svg',
    nav:[
      {text:'首页',link:'/'},
      {text:'原版说明书',link:'/guide/',activeMatch:'^/(guide|archive)/'},
      {text:'AI 图鉴',link:'/gallery/',activeMatch:'^/gallery/'},
      {text:'美术档案',link:'/artwork/'}
    ],
    socialLinks:[{icon:'github',link:'https://github.com/hr567/VirtualLife'}],
    sidebar:{'/guide/':side,'/archive/':side},
    outline:{label:'本页目录',level:[2,3]},sidebarMenuLabel:'章节',returnToTopLabel:'返回顶部',
    darkModeSwitchLabel:'外观',darkModeSwitchTitle:'切换到深色模式',lightModeSwitchTitle:'切换到浅色模式',
    docFooter:{prev:'上一章',next:'下一章'},
    search:{provider:'local',options:{
      miniSearch:{_splitIntoSections:searchSections,searchOptions:{prefix:true,fuzzy:false}},
      translations:{button:{buttonText:'搜索文档',buttonAriaLabel:'搜索文档'},modal:{
        displayDetails:'显示详情',resetButtonTitle:'清空',backButtonTitle:'返回',noResultsText:'没有找到相关内容',footer:{selectText:'选择',navigateText:'切换',closeText:'关闭'}
      }}
    }},
    footer:{message:'虚拟人生 · 1999　　原版游戏与说明书版权归原权利人所有。', copyright:'AI 设定图仅用于美术研究，详见美术档案。'}
  },
  sitemap:{hostname:'https://hr567.github.io/VirtualLife/'}
})

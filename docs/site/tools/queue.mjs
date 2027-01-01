import {site,json,save,directions} from './common.mjs'
import {existsSync} from 'node:fs'
import {resolve} from 'node:path'
import assert from 'node:assert/strict'

const catalog=json(site+'data/inventory.json')
const editions=json(site+'data/editions.json')
const reviews=json(site+'data/review.json')
const views=['正面，平视','背面，平视','左侧面，正面朝画面左侧','右侧面，正面朝画面右侧','从正上方向下，前缘在画面下方','从正下方向上，前缘在画面上方','左前方 45°，正面朝画面左侧','右前方 45°，正面朝画面右侧']
const dir=process.argv[2]||'output/gallery/source'
const remaining=catalog.filter(x=>!editions[x.id]||reviews[x.id]?.state==='需重做')
const ids=process.argv.slice(3)
const batch=ids.length?ids.map(id=>remaining.find(x=>x.id===id)):remaining.slice(0,10)
assert(batch.every(Boolean)&&new Set(batch).size===batch.length&&batch.length<=10)
const items=batch.map(x=>{
  const location=resolve(dir,x.id)
  const reference=x.reference?resolve(site+'public',x.reference):x.source
  const prompt='为《虚拟人生》制作独立的'+x.name+'设定图，参考'+x.source+'。接近原版的 1999 年预渲染游戏风格。'+
    '一次生成一张图，单个主体完整居中，正交投影，无透视，白底无投影，均匀柔光，无文字标注，四周留白。'+
    '人物采用自然 A 字站姿。以正面为准锁定造型、颜色、姿势和配件，只改变相机朝向。目标 2048 × 2048，保留生成的原始尺寸。'
  return {...x,reference,views:directions.map((k,i)=>({
    type:k,file:location+'/'+k+'.png',ready:existsSync(location+'/'+k+'.png'),
    reference:i?location+'/front.png':reference,prompt:prompt+'视角为'+views[i]+'。'
  }))}
})
save('output/gallery/queue.json',{remaining:remaining.length,items})
console.log(remaining.length,'sets remaining. Next batch:',items.map(x=>x.id).join(' '))

import { withBase } from 'vitepress'
import inventory from '../../data/inventory.json'
import editions from '../../data/editions.json'
import reviews from '../../data/review.json'

type Edition = {
  version:string,bytes:number,sha256:string,zip:string,
  views:Record<string,{width:number,height:number}>
}
const generated=editions as Record<string,Edition>
const checks=reviews as Record<string,{state:string,note?:string}>
export const angles:Record<string,string>={
  front:'正视图',back:'后视图',left:'左视图',right:'右视图',top:'顶视图',bottom:'底视图',
  left_front:'左前 45°',right_front:'右前 45°',overview:'八视图汇总'
}
export const list=inventory.map(x=>({
  ...x,images:generated[x.id],note:checks[x.id]?.note,
  state:checks[x.id]?.state||(generated[x.id]?'待验收':'待生成')
}))
export type Subject=typeof list[number]
export const url=(x:Subject)=>withBase('/gallery/'+x.category+'/'+x.id+'.html')
export const picture=(x:Subject,angle='thumb')=>x.images?
  withBase('/gallery/'+x.id+'/'+angle+'.webp'):x.reference?withBase('/'+x.reference):''
export const download=(x:Subject)=>'https://github.com/hr567/VirtualLife/releases/download/'+x.images.version+'/'+x.images.zip

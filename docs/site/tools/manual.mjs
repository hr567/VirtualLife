import { readFileSync, existsSync, rmSync } from 'node:fs'
import { parse } from 'parse5'
import assert from 'node:assert/strict'
import { verifyManual } from '../../tools/verify-manual.mjs'
import { site, pages, chapters, slug, json, write, escapeHtml as esc } from './common.mjs'

const manual='docs/manual/', publicDir=site+'public/original/'
await verifyManual()
const files=json(manual+'provenance.json').files.map(f=>f.path)
assert.deepEqual(Object.keys(pages).sort(),files.filter(f=>f.endsWith('.htm')).map(f=>f.slice(0,-4)).sort())
const used=new Set()
for(const f of files)write(publicDir+f,readFileSync(manual+f))
const pathFor=id=>'/guide/'+slug(id)
const decoder=new TextDecoder('gb2312',{fatal:true})
const children=node=>node.childNodes||[]
const body=doc=>doc.childNodes.find(n=>n.tagName==='html').childNodes.find(n=>n.tagName==='body')
const plain=node=>node.nodeName==='#text'?node.value:children(node).map(plain).join('')
const normalized=node=>plain(node).replace(/\s+/g,'')
function render(n,level=0){
  const tag=n.nodeName
  const a=Object.fromEntries((n.attrs||[]).map(v=>[v.name,v.value]))
  if(tag==='#text')return esc(n.value.replace(/\s+/g,' '))
  if(tag==='br')return '<br>'
  if(tag==='img'){
    assert(files.includes(a.src),a.src)
    used.add(a.src)
    return '<img loading="lazy" src="/original/'+a.src+'" alt="'+esc(a.alt||a.src.split('/')[1])+'">'
  }
  const content=children(n).map(c=>render(c,level+(tag==='table'?1:0))).join('').trim()
  if(!content)return ''
  if(tag==='a'){
    const id=a.href?.replace(/\.htm$/,'')
    if(!id)return content
    assert(Object.hasOwn(pages,id),a.href)
    return '<a href="/VirtualLife'+pathFor(id)+'.html">'+content+'</a>'
  }
  // The outer FrontPage layout table contains the entire chapter. Preserve data tables only.
  if(tag==='table'&&level>0)return '<div class="scrolltable" tabindex="0" role="region" aria-label="原版表格，可横向滚动"><table>'+content+'</table></div>'
  if(level>1&&['tbody','tr','td','th','thead'].includes(tag)){
    const spans=['colspan','rowspan'].filter(k=>/^\d+$/.test(a[k])).map(k=>' '+k+'="'+a[k]+'"').join('')
    const title=['#008000','#000080','#004080'].includes(a.bgcolor?.toLowerCase())
    return '<'+tag+spans+(title?' class="caption"':'')+'>'+content+'</'+tag+'>'
  }
  if(tag==='td'&&level===1)return '<section>'+content+'</section>'
  if(['strong','b','i','sup','sub','u','p','em','li','ul','ol','center'].includes(tag)){
    const t=tag==='center'?'div':tag
    return '<'+t+'>'+content+'</'+t+'>'
  }
  return content
}
for(const [id,title] of Object.entries(pages)){
  const doc=body(parse(decoder.decode(readFileSync(manual+id+'.htm'))))
  const html=render(doc)
  assert.equal(normalized(body(parse(html))),normalized(doc),id)
  write(site+'guide/'+slug(id)+'.md','# '+title+'\n\n<div class="manual-text">'+html+'</div>\n\n<a class="source-link" href="/VirtualLife/original/'+id+'.htm" target="_blank" rel="noopener">查看光盘原页 ↗</a>\n')
}
const unreferenced=files.filter(f=>!f.endsWith('.htm')&&!used.has(f))
const toc=Object.entries(chapters).map(([g,items])=>'## '+g+'\n\n'+Object.entries(items).map(([id,title])=>'- ['+title+']('+pathFor(id)+')').join('\n')).join('\n\n')
write(site+'guide/index.md','# 原版游戏说明书\n\n[从光盘封面开始阅读](/guide/main)　·　<a href="/VirtualLife/original/main.htm" target="_blank" rel="noopener">查看原始 HTML 版本</a>\n\n'+toc+'\n\n## 原版资料\n\n[游戏内帮助](/archive/help)　·　[原版图片资料](/archive/images)\n')
const help=json('framework/data/catalog/native-shell.json').help
const blocks=[...help.basics,...help.spirits,...help.items.map(x=>x.lines)]
write(site+'archive/help.md','# 游戏内帮助\n\n'+blocks.map(([t,...lines])=>'## '+t.replace(/[【】]/g,'')+'\n\n'+lines.map(s=>s.trim()?esc(s.trim()):'\n\n').join('')).join('\n\n')+'\n')
const photoList=list=>'<div class="album">'+list.map(f=>'<figure><img loading="lazy" src="/original/'+f+'" alt="'+f+'"><figcaption>'+f+'</figcaption></figure>').join('')+'</div>\n'
write(site+'archive/images.md','# 原版图片资料\n\n## 未在原页引用的图片\n\n'+photoList(unreferenced)+'\n## 说明书插图\n\n'+photoList([...used]))
const entries=json(site+'data/inventory.json')
for(const category of new Set(entries.map(x=>x.category))){
  const dir=site+'gallery/'+category
  assert(/^[a-z-]+$/.test(category))
  // Only the generated resource routes live in these directories.
  if(existsSync(dir))rmSync(dir,{recursive:true})
}
for(const x of entries){
  assert(/^[\w-]+$/.test(x.id))
  const link=x.category+'/'+x.id
  write(site+'gallery/'+link+'.md','---\nlayout: page\ntitle: '+JSON.stringify(x.name+' · '+x.id)+'\n---\n\n<ResourceDetail asset="'+x.id+'" />\n')
}
console.log(Object.keys(pages).length+' chapters, '+used.size+' inline images, '+unreferenced.length+' supplemental images, '+blocks.length+' help entries, '+entries.length+' objects')

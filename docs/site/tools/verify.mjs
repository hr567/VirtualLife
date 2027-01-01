import assert from 'node:assert/strict'
import {readFileSync,readdirSync,statSync,existsSync} from 'node:fs'
import {parse} from 'parse5'
import {site,json,sha,pages,slug} from './common.mjs'

const root=site+'.vitepress/dist/'
const files=readdirSync(root,{recursive:true}).filter(f=>statSync(root+f).isFile())
const size=files.reduce((sum,f)=>sum+statSync(root+f).size,0)
assert(size<850*1024**2,'Pages site exceeds the 850 MiB budget')
const original=json('docs/manual/provenance.json').files
for(const f of original)assert.equal(sha(readFileSync(root+'original/'+f.path)),f.sha256,f.path)
const catalog=json(site+'data/inventory.json')
const expected=new Map(Object.keys(pages).map(id=>['guide/'+slug(id)+'.html',id]))
for(const f of expected.keys())assert(files.includes(f),f)
for(const x of catalog)assert(files.includes('gallery/'+x.category+'/'+x.id+'.html'),x.id)
const decode=new TextDecoder('gb2312',{fatal:true})
function* walk(node){
  yield node
  for(const child of node.childNodes||[])yield* walk(child)
}
const attr=(n,key)=>n.attrs?.find(a=>a.name===key)?.value
const plain=n=>[...walk(n)].filter(c=>c.nodeName==='#text').map(c=>c.value).join('').replace(/\s/g,'')
const help=json('framework/data/catalog/native-shell.json').help
const entries=[...help.basics,...help.spirits,...help.items.map(item=>item.lines)]
assert.equal(entries.length,24)
const helpText=plain(parse(readFileSync(root+'archive/help.html','utf8')))
for(const [title,...lines] of entries){
  assert(helpText.includes(title.replace(/[【】\s]/g,'')),title)
  for(const line of lines)assert(helpText.includes(line.replace(/\s/g,'')),line)
}
const errors=new Set()
let links=0
for(const path of files.filter(f=>f.endsWith('.html'))){
  const nodes=[...walk(parse(readFileSync(root+path,'utf8')))]
  const id=expected.get(path)
  if(id){
    const raw=parse(decode.decode(readFileSync('docs/manual/'+id+'.htm')))
    const body=[...walk(raw)].find(n=>n.tagName==='body')
    const content=nodes.find(n=>attr(n,'class')?.split(' ').includes('manual-text'))
    assert(content,id+' missing text')
    assert(plain(content)===plain(body),id+' chapter changed')
    const images=n=>[...walk(n)].filter(x=>x.tagName==='img').map(x=>attr(x,'src').replace(/^\/VirtualLife\/original\//,''))
    assert.deepEqual(images(content),images(body),id+' illustration order')
  }
  for(const node of nodes){
    const href=attr(node,'href')||attr(node,'src')
    if(!href||/^(?:#|[a-z]+:|\/\/)/i.test(href))continue
    const url=new URL(href,'https://example.org/VirtualLife/'+path)
    let target=decodeURIComponent(url.pathname)
    if(target.endsWith('/'))target+='index.html'
    if(!target.startsWith('/VirtualLife/')||!existsSync(root+target.slice('/VirtualLife/'.length)))errors.add(path+' → '+href)
    links++
  }
}
assert.equal(errors.size,0,[...errors].slice(0,12).join('\n'))
console.log(original.length,'original files,',expected.size,'chapters,',catalog.length,'assets,',links,'links,',(size/1024**2).toFixed(1),'MiB')

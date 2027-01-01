// Original images are supplied by Codex, never regenerated during a site build.
import { readFileSync,existsSync,readdirSync } from 'node:fs'
import { resolve,join } from 'node:path'
import { zipSync,unzipSync,strToU8 } from 'fflate'
import assert from 'node:assert/strict'
import sharp from 'sharp'
import { json,save,site,write,directions,sha } from './common.mjs'
const objects=json(site+'data/inventory.json')
const index=site+'data/editions.json'
const editions=existsSync(index)?json(index):{}
const catalog=new Map(objects.map(obj=>[obj.id,obj]))
const publicDir=site+'public/gallery/'
const review=json(site+'data/review.json')
assert(catalog.size===objects.length&&catalog.size>=428)
assert.equal(objects.filter(x=>x.category==='spirits').length,40)
const target='output/gallery/'
const [operation,source,version]=process.argv.slice(2)
const imageRecord=async buf=>{
  const {format,width,height}=await sharp(buf).metadata()
  assert(format==='png'&&width===height&&width>=128&&width<=5000,'Expect native square PNG')
  return {width,height,sha256:sha(buf),bytes:buf.length}
}
async function preview(id,key,buf,size){
  const result=await sharp(buf).resize({width:size,withoutEnlargement:true}).webp({quality:87}).toBuffer()
  write(publicDir+id+'/'+key+'.webp',result)
  return sha(result)
}
async function pack(id) {
  const obj=catalog.get(id)
  assert(obj,'Unknown subject '+id)
  const dir=join(resolve(source),id)
  const keys=directions.filter(k=>existsSync(join(dir,k+'.png')))
  assert.deepEqual(keys,directions,id+' missing views')
  const files={},views={},tiles=[]
  let max=0
  for(const key of keys){
    const name=key+'.png',buf=readFileSync(join(dir,name))
    const record=await imageRecord(buf)
    max=Math.max(max,record.width)
    files[name]=buf
    views[key]={...record,preview:await preview(id,key,buf,1024)}
  }
  assert.equal(new Set(Object.values(views).map(x=>x.sha256)).size,8,id+' duplicate images')
  for(const [i,k] of keys.entries()){
    const offset=Math.floor((max-views[k].width)/2)
    tiles.push({input:files[k+'.png'],left:i%4*max+offset,top:Math.floor(i/4)*max+offset})
  }
  files['overview.png']=await sharp({create:{width:4*max,height:2*max,channels:3,background:'#ffffff'}})
    .composite(tiles).png().toBuffer()
  const concept=join(dir,'concept.png')
  if(existsSync(concept))files['concept.png']=readFileSync(concept)
  const overview=await preview(id,'overview',files['overview.png'],1600)
  const thumb=await preview(id,'thumb',files['front.png'],256)
  const metadata={id,name:obj.name,version,source:obj.source,generator:'Codex ImageGen',
    orientation:'Object-relative. front is image_url, others are view_type.',views,overview,thumb,
    originalHashes:Object.fromEntries(Object.entries(files).map(([k,b])=>[k,sha(b)]))}
  files['metadata.json']=strToU8(JSON.stringify(metadata,null,2))
  const zip=zipSync(files,{level:0,mtime:new Date('2020-01-01T12:00:00Z')})
  const copies=unzipSync(zip)
  for(const [k,buf] of Object.entries(files))assert.equal(sha(copies[k]),sha(buf),id+'/'+k)
  const name=id+'-'+version+'.zip'
  write(target+version+'/'+name,zip)
  editions[id]={...metadata,zip:name,sha256:sha(zip),bytes:zip.length}
  console.log(id,keys.length,'views',zip.length,'bytes')
}
if(operation==='pack'){
  assert(source&&/^art-[a-z0-9-]+$/.test(version||''),'Usage: pnpm gallery:package <source> art-<version>')
  const batch=readdirSync(source,{withFileTypes:true}).filter(d=>d.isDirectory()).map(d=>d.name)
  assert(batch.length&&batch.length<=10,'Expect 1–10 asset directories')
  for(const id of batch)await pack(id)
  write(target+version+'/SHA256SUMS',batch.map(id=>editions[id].sha256+'  '+editions[id].zip+'\n').join(''))
  save(index,editions)
}
for(const x of objects){
  assert(x.reference&&existsSync(site+'public/'+x.reference),'Missing reference for '+x.id)
  const e=editions[x.id]
  if(!e)continue
  assert.equal(e.id,x.id)
  assert.equal(e.name,x.name)
  assert.equal(x.source,e.source)
  assert.deepEqual(Object.keys(e.views),directions)
  assert.equal(new Set(Object.values(e.views).map(v=>v.sha256)).size,8)
  for(const key of [...directions,'overview','thumb']){
    const buf=readFileSync(publicDir+x.id+'/'+key+'.webp')
    assert.equal(sha(buf),e.views[key]?.preview??e[key],x.id+'/'+key)
    const info=await sharp(buf).metadata()
    assert(info.format==='webp'&&info.width<=(key==='overview'?1600:key==='thumb'?256:1024))
  }
  assert.equal(e.zip,x.id+'-'+e.version+'.zip')
  if(['已验收','已发布'].includes(review[x.id]?.state)){
    assert.equal(review[x.id].sha256,e.sha256,'Approval is not for this package')
    assert.equal(review[x.id].version,e.version)
  }
}
for(const id of Object.keys(editions))assert(catalog.has(id))
for(const [id,entry] of Object.entries(review)){
  assert(catalog.has(id)&&['待生成','生成中','待验收','需重做','已验收','已发布'].includes(entry.state))
  if(['已验收','已发布'].includes(entry.state))assert(editions[id])
}
console.log(catalog.size,'subjects,',Object.keys(editions).length,'complete sets packaged')

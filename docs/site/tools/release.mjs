// Run explicitly after reviewing a complete batch. Never called from a site build.
import {execFileSync} from 'node:child_process'
import {readFileSync} from 'node:fs'
import assert from 'node:assert/strict'
import {json,save,sha,site} from './common.mjs'

const tag=process.argv[2]
assert(/^art-[a-z0-9-]+$/.test(tag||''),'Supply an art-* tag')
const folder='output/gallery/'+tag+'/'
const repo='hr567/VirtualLife'
const sets=Object.values(json(site+'data/editions.json')).filter(s=>s.version===tag)
const reviews=json(site+'data/review.json')
assert(sets.length>0&&sets.length<=10)
const hashes=new Map([['SHA256SUMS',sha(readFileSync(folder+'SHA256SUMS'))]])
for(const set of sets){
  assert.equal(sha(readFileSync(folder+set.zip)),set.sha256,set.zip)
  assert.equal(reviews[set.id]?.sha256,set.sha256,'Check views and approve this package first: '+set.id)
  assert(['已验收','已发布'].includes(reviews[set.id].state))
  hashes.set(set.zip,set.sha256)
}
assert.equal(readFileSync(folder+'SHA256SUMS','utf8').trim().split('\n').sort().join('\n'),
  sets.map(x=>x.sha256+'  '+x.zip).sort().join('\n'))
const release=(op,...args)=>execFileSync('gh',['release',op,tag,'--repo',repo,...args],{encoding:'utf8'})
// Older gh release view versions omit the digest in the formatted asset list.
const {apiUrl}=JSON.parse(release('view','--json','apiUrl'))
const id=apiUrl.split('/').at(-1)
assert(/^\d+$/.test(id))
function status(){
  const info=JSON.parse(execFileSync('gh',['api','repos/'+repo+'/releases/'+id],{encoding:'utf8'}))
  return {isDraft:info.draft,assets:info.assets,url:info.html_url,tagName:info.tag_name}
}
const draft=status()
assert.equal(draft.tagName,tag)
for(const [name,digest] of hashes){
  const found=draft.assets.find(x=>x.name===name)
  if(found)assert.equal(found.digest,'sha256:'+digest,name+' differs on GitHub')
  else{
    assert(draft.isDraft,'Cannot add missing files to a published release')
    release('upload',folder+name)
  }
}
function check(remote){
  assert.equal(remote.assets.length,hashes.size)
  for(const [name,digest] of hashes){
    const a=remote.assets.find(x=>x.name===name)
    assert(a&&a.state==='uploaded'&&a.digest==='sha256:'+digest,name)
  }
}
check(status())
if(draft.isDraft)release('edit','--draft=false','--latest=false')
const result=status()
assert(!result.isDraft)
check(result)
for(const x of sets)reviews[x.id].state='已发布'
save(site+'data/review.json',reviews)
console.log(result.url)

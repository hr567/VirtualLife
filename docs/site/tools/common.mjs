import { readFileSync, mkdirSync, writeFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { dirname } from 'node:path'
import { createHash } from 'node:crypto'

process.chdir(fileURLToPath(new URL('../../../',import.meta.url)))
export const site='docs/site/'
export const json=p=>JSON.parse(readFileSync(p,'utf8'))
export function write(p,data) {
  mkdirSync(dirname(p),{recursive:true})
  writeFileSync(p,data)
}
export const save=(p,data)=>write(p,JSON.stringify(data,null,2)+'\n')
export const sha=data=>createHash('sha256').update(data).digest('hex')
export const chapters=json(site+'data/chapters.json')
export const pages=Object.assign({},...Object.values(chapters))
export const slug=id=>id==='index'?'contents':id
export const directions=['front','back','left','right','top','bottom','left_front','right_front']
export const escapeHtml=s=>s.replaceAll('&','&amp;').replaceAll('<','&lt;').replaceAll('>','&gt;').replaceAll('"','&quot;').replaceAll('{','&#123;').replaceAll('}','&#125;')

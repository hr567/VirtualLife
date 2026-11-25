import { readFile } from 'node:fs/promises';
import { createHash } from 'node:crypto';
import path from 'node:path';
import { pathToFileURL } from 'node:url';
export async function verifyManual(directory='public/manual') {
  const manifest=JSON.parse(await readFile(path.join(directory,'provenance.json'),'utf8'));
  if(manifest.version!==1||manifest.files.length!==269||manifest.files.filter(f=>f.path.endsWith('.htm')).length!==34) throw new Error('Incomplete original manual');
  const known=new Set(manifest.files.map(f=>f.path));
  for(const file of manifest.files) {
    if(file.path!==file.path.toLowerCase() || file.path.split('/').some(p=>p==='..'||!p)||! /\.(htm|jpg|gif)$/.test(file.path)) throw new Error('Unsafe manual path: '+file.path);
    const bytes=await readFile(path.join(directory,file.path));
    const hash=createHash('sha256').update(bytes).digest('hex');
    if(hash!==file.sha256||bytes.length!==file.bytes) throw new Error('Manual integrity mismatch: '+file.path);
    if(!file.path.endsWith('.htm')&&hash!==file.sourceSha256) throw new Error('Original manual image modified: '+file.path);
    if(file.path.endsWith('.htm')) {
      for(const match of bytes.toString('latin1').matchAll(/\b(?:href|src|background)\s*=\s*["']([^"']+)["']/gi)) {
        if(/^(?:[a-z][a-z0-9+.-]*:|\/\/|#)/i.test(match[1])) continue;
        const target=path.posix.normalize(path.posix.join(path.posix.dirname(file.path),match[1].split(/[?#]/)[0]));
        if(!known.has(target)) throw new Error('Broken original manual link: '+file.path+' -> '+target);
      }
    }
  }
  return {pages:34,images:235,files:269};
}
if(process.argv[1]&&import.meta.url===pathToFileURL(path.resolve(process.argv[1])).href) {
  console.log(JSON.stringify(await verifyManual(process.argv[2])));
}

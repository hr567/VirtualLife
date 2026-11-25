// Export the original HTML manual without changing prose or image bytes.
// Only local URL casing changes: the original Windows CD was case insensitive.
import { readFile, readdir, mkdir, writeFile } from 'node:fs/promises';
import { createHash } from 'node:crypto';
import path from 'node:path';
const source=path.resolve(process.argv[2]??'E:/Help');
const destination=path.resolve('public/manual');
const sha=bytes=>createHash('sha256').update(bytes).digest('hex');
const entries=await readdir(source,{recursive:true,withFileTypes:true});
const manifest={version:1,source:'Original disc Help/',htmlEncoding:'gb2312',adaptation:'Local URL and file-name casing only; text encoding and all images retained.',files:[]};
for(const entry of entries.filter(e=>e.isFile()).sort((a,b)=>(a.parentPath+'/'+a.name).localeCompare(b.parentPath+'/'+b.name))){
  const input=path.join(entry.parentPath,entry.name);
  const relative=path.relative(source,input).replaceAll('\\','/');
  if(!/\.(htm|jpg|gif)$/i.test(relative)) throw new Error('Unexpected manual file: '+relative);
  const target=relative.toLowerCase(), original=await readFile(input);
  let output=original;
  if(target.endsWith('.htm')){
    const text=original.toString('latin1');
    if(/<script|<object|<embed/i.test(text)) throw new Error('Unexpected active manual content: '+relative);
    output=Buffer.from(text.replace(/\b(href|src|background)\s*=\s*(["'])([^"']+)\2/gi,(all,attr,quote,url)=>{
      if(/^(?:[a-z][a-z0-9+.-]*:|\/\/|#)/i.test(url)) return all;
      return attr+'='+quote+url.replaceAll('\\','/').toLowerCase()+quote;
    }),'latin1');
  }
  await mkdir(path.dirname(path.join(destination,target)),{recursive:true});
  await writeFile(path.join(destination,target),output);
  manifest.files.push({source:relative,path:target,bytes:output.length,sourceSha256:sha(original),sha256:sha(output)});
}
await writeFile(path.join(destination,'provenance.json'),JSON.stringify(manifest,null,2)+'\n');
console.log(JSON.stringify({files:manifest.files.length,pages:manifest.files.filter(f=>f.path.endsWith('.htm')).length,bytes:manifest.files.reduce((n,f)=>n+f.bytes,0)}));

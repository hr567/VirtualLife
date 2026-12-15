// Independent comparison to the disc's indexed BMP. A duplicate frame is
// legitimate when two careers share a source or the 3D scene is an illustration.
import { createHash } from 'node:crypto';
import { readFile, writeFile } from 'node:fs/promises';
import sharp from 'sharp';

function decode(bmp,media){
  const {width,height,topDown,pixelOffset,compression,bitsPerPixel}=media;
  if(compression!==0||bitsPerPixel!==8||bmp.readUInt32LE(14)!==40)
    throw Error('Expected uncompressed indexed BMP');
  const stride=(width+3)&~3;
  const pixels=Buffer.alloc(width*height*3);
  for(let y=0;y<height;y++)for(let x=0;x<width;x++){
    const index=bmp[pixelOffset+(topDown?y:height-y-1)*stride+x];
    for(let c=0;c<3;c++)pixels[(y*width+x)*3+c]=bmp[54+index*4+2-c];
  }
  return pixels;
}

export async function checkIllustrations(dir,output,records,manifest){
  const results=[],hashes=new Map(),slots=new Set();
  const plates=JSON.parse(await readFile('artwork/hd/index.json','utf8'));
  for(const {file,style,resource,scene} of records){
    const hash=manifest.resources[resource].sha256;
    const object=manifest.objects.find(o=>o.sha256===hash);
    const {width,height}=object.media;
    const bmp=await readFile(dir+'/'+object.path);
    if(createHash('sha256').update(bmp).digest('hex')!==hash)throw Error('Original hash mismatch '+resource);
    const left=width===500?70:0,top=width===500?31:0;
    const expected=decode(bmp,object.media);
    const actual=await sharp(output+'/'+file).extract({left,top,width,height}).removeAlpha().raw().toBuffer();
    if(slots.has(style+'-'+scene))throw Error('Duplicate slot '+scene);
    slots.add(style+'-'+scene);
    const signature=createHash('sha256').update(actual).digest('hex');
    if(style==='2dhd')hashes.set(scene,signature);
    if(style==='3d' && hashes.get(scene)!==signature)throw Error('Illustration changed in 3D '+file);
    // Compare broad features separately from the high-frequency dither removed
    // during reconstruction. The original renderer must remain pixel exact.
    const reduce=buffer=>sharp(buffer,{raw:{width,height,channels:3}}).resize(32,24,{fit:'fill'}).raw().toBuffer();
    const a=await reduce(expected), b=await reduce(actual);
    const mae=a.reduce((sum,v,i)=>sum+Math.abs(v-b[i]),0)/a.length;
    if(style==='2d'){
      if(!actual.equals(expected))throw Error('Original pixel mismatch '+file);
    }else{
      // Reconstruction intentionally changes dither. Match every displayed
      // pixel against the actual high-resolution plate at the sample centre
      // selected by present.wgsl for a 640x480 viewport at internal scale 2.
      if(plates[resource]!==hash.slice(0,20)+'.webp')throw Error('Wrong plate '+resource);
      const {data,info}=await sharp('artwork/hd/'+plates[resource]).removeAlpha().raw().toBuffer({resolveWithObject:true});
      if(info.width!==width*2||info.height!==height*2)throw Error('Unexpected HD plate size '+resource);
      for(let y=0;y<height;y++)for(let x=0;x<width;x++){
        const start=((2*y+1)*info.width+2*x+1)*3;
        const dest=(y*width+x)*3;
        for(let c=0;c<3;c++)if(data[start+c]!==actual[dest+c])
          throw Error('Unexpected GPU plate pixel '+file+' at '+x+','+y);
      }
    }
    results.push({file,resource,original:hash,signature,meanAbsError:mae});
  }
  await writeFile(output+'/source-comparison.json',JSON.stringify(results,null,2));
  if(results.length!==166*3)throw Error('Incomplete illustration review');
  console.log(results.length,'illustrations checked against BMP and HD plate pixels');
}

export async function renderIndex(output,records){
 const slots=records.filter(r=>r.style==='2d').map(r=>r.scene);
 const html=slots.map((scene,i)=>'<article><h2>'+scene+'</h2>'+[0,1,2].map(k=>records[i+k*slots.length]).map(r=>'<a href="'+r.file+'"><img loading="lazy" alt="'+r.style+'" src="'+r.file+'"></a>').join('')+'</article>').join('\n');
 await writeFile(output+'/index.html','<!doctype html><meta charset="utf-8"><title>事件与结局场景校验</title><style>body{background:#241e1b;color:#fff2c7;font:15px system-ui;text-align:center}img{max-width:32%;height:auto;margin:3px}article{margin:2em auto}</style><h1>事件与结局 · 2D / 2DHD / 3D</h1>'+html);
}

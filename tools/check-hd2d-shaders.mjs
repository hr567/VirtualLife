import {chromium} from '@playwright/test';
import {readFile} from 'node:fs/promises';
import {staticServer} from './serve-test-site.mjs';
import {browserOptions} from '../tests/bevy-web/browser.ts';
const server=staticServer(process.env.TEST_SITE_ROOT??'output/test-site','/VirtualLife/');
await new Promise(resolve=>server.listen(0,'127.0.0.1',resolve));
const browser=await chromium.launch(browserOptions);
try{
 const page=await browser.newPage();
 await page.goto('http://127.0.0.1:'+server.address().port+'/VirtualLife/assets/styles/manifest.json');
 for(const file of ['world/hd','world/post','layers']){
  const code=await readFile('crates/virtual-life-render/src/'+file+'.wgsl','utf8');
  const errors=await page.evaluate(async({code,file})=>{
    const adapter=await navigator.gpu.requestAdapter();
    const device=await adapter.requestDevice();
    device.pushErrorScope('validation');
    const module=device.createShaderModule({code});
    const result=await module.getCompilationInfo();
    for(const shadow of file==='world/hd'?[true,false]:[false]){
     device.createRenderPipeline({layout:'auto',vertex:{module,entryPoint:shadow?'sun_vs':'vs'},
       fragment:{module,entryPoint:shadow?'sun_fs':'fs',targets:shadow?[]:[{format:file==='world/hd'?'rgba16float':'rgba8unorm'}]},
       depthStencil:file==='world/hd'?{format:'depth32float',depthWriteEnabled:true,depthCompare:'less-equal'}:undefined});
    }
    const error=await device.popErrorScope();device.destroy();
    return [...result.messages.map(m=>[m.lineNum,m.message]),error?.message].filter(Boolean);
  },{code,file});
  console.log(file,errors);
  if(errors.length)process.exitCode=1;
 }
} finally {await browser.close();server.close()}

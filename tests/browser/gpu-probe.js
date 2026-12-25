// Playwright-only probe of the 640x480 retained GPU attachment. A copy is
// encoded after its last pass, in the same command buffer and submission.
// The offscreen canvas is only a convenient crop/PNG encoder for assertions.
(() => {
  if (!window.GPUCommandEncoder || window.__gpuFrames) return;
  const width=640, height=480, size=width*height*4;
  const canvas=document.createElement('canvas');
  canvas.width=width; canvas.height=height;
  const context=canvas.getContext('2d',{willReadFrequently:true});
  let pending=Promise.resolve();
  const probe=window.__gpuFrames={
    submit(image){context.putImageData(image,0,0);},
    read(surface){
      if(surface.id!=='game-canvas') throw Error('Unexpected readback target');
      return context;
    },
    drain(){return pending;}
  };
  const views=new WeakMap(),outputs=new WeakMap(),copies=new WeakMap();
  function hook(proto,name,action){
    const original=proto[name];
    proto[name]=function(...args){return action.call(this,original,args);};
  }
  hook(GPUDevice.prototype,'createTexture',function(original,args){
    const texture=original.apply(this,args);
    if(texture.label==='retained' && texture.format==='rgba8unorm' && texture.width===width && texture.height===height){
      hook(texture,'createView',(create,desc)=>{
        const view=create.apply(texture,desc);
        views.set(view,{device:this,texture});return view;
      });
    }
    return texture;
  });
  hook(GPUCommandEncoder.prototype,'beginRenderPass',function(original,args){
    const output=views.get(args[0].colorAttachments[0]?.view);
    if(output)outputs.set(this,output);
    return original.apply(this,args);
  });
  hook(GPUCommandEncoder.prototype,'finish',function(original,args){
    const output=outputs.get(this);
    if(!output)return original.apply(this,args);
    const buffer=output.device.createBuffer({size,usage:GPUBufferUsage.MAP_READ|GPUBufferUsage.COPY_DST});
    this.copyTextureToBuffer({texture:output.texture},{buffer,bytesPerRow:width*4},[width,height]);
    const commands=original.apply(this,args);
    copies.set(commands,buffer);return commands;
  });
  hook(GPUQueue.prototype,'submit',function(original,args){
    const result=original.apply(this,args);
    for(const commands of args[0]){
      const buffer=copies.get(commands);
      if(!buffer)continue;
      // Bind observers at submission, even if mapping finishes after the next input.
      const observer=probe.submit;
      const ready=buffer.mapAsync(GPUMapMode.READ);
      pending=pending.then(async()=>{
        try{
          await ready;
          observer.call(probe,new ImageData(new Uint8ClampedArray(buffer.getMappedRange().slice(0)),width,height),0,0);
        }finally{buffer.destroy();}
      });
    }
    return result;
  });
})();

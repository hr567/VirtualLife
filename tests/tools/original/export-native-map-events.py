"""Extract level and spirit presentation resources from complete original routines.
Runs 00424ae0 and 0041ea10 with display/audio/input/clock stubs; retains their
actual resource selection, coordinates, explicit frame loops and delays.
"""
import importlib.util
import json
import wave
from pathlib import Path
spec=importlib.util.spec_from_file_location('save_oracle',Path(__file__).resolve().parents[3] / 'tests/tools/original/original-save-vectors.py')
o=importlib.util.module_from_spec(spec);spec.loader.exec_module(o)
from unicorn.x86_const import UC_X86_REG_ECX,UC_X86_REG_EIP
manifest=json.loads((o.ROOT/'framework/data/manifest.json').read_text(encoding='utf8'))
objects={x['sha256']:x for x in manifest['objects']}
def resource(raw):
    raw=raw.replace('\\','/').lower()
    return next(x for x in [raw,'install/'+raw,'cd/data/'+raw,'cd/'+raw] if x in manifest['resources'])
def media(r):return objects[manifest['resources'][r]['sha256']]['media']
def duration_ms(r):
    path=o.ROOT/'frontend/client'/objects[manifest['resources'][r]['sha256']]['path']
    with wave.open(str(path),'rb') as audio:
        return (audio.getnframes()*1000+audio.getframerate()-1)//audio.getframerate()

class Presentation(o.Machine):
    def __init__(self):
        self.active=False;self.objects={};self.resources=[];self.frames=[];self.layers=[];self.clock=0;self.audio={};self.sounds=[];self.numbers=[]
        super().__init__()
        o.put(self.vm,0x46b08c,0x30000100);o.put(self.vm,0x46b110,0x30000110)
        o.put(self.vm,0x200f0008,0x30000120)
        self.active=True
    def hook(self,vm,address,size,_):
        if not self.active:return super().hook(vm,address,size,_)
        obj=vm.reg_read(UC_X86_REG_ECX)
        if address in [0x4582d0,0x458830]:
            anim=address==0x4582d0
            raw=o.cstring(vm,self.arg(3 if anim else 1)).decode('ascii')
            r=resource(raw);m=media(r)
            row={'resource':r,'x':self.arg(1)if anim else 0,'y':self.arg(2)if anim else 0,'width':m['width'],'height':m['height'],'frameCount':m.get('frames',1)}
            self.objects[obj]=row;self.resources.append(row.copy())
            o.put(vm,obj,0x200f0000)
            if anim:
                for off,v in [(0xc,row['x']),(0x10,row['y']),(0x14,row['width']),(0x18,row['height']),(0x24,row['frameCount']),(0x1c,0)]:o.put(vm,obj+off,v)
            else:
                o.put(vm,obj+4,row['width']);o.put(vm,obj+8,row['height'])
            self.ret(20 if anim else 12,value=obj)
        elif address==0x4585a0:
            o.put(vm,obj+0x1c,self.arg(0));self.ret(4)
        elif address in [0x458550,0x458570]:
            row=self.objects[obj].copy();row.update(frame=o.get(vm,obj+0x1c),x=o.get(vm,obj+0xc),y=o.get(vm,obj+0x10))
            self.layers.append(row);self.ret(4 if address==0x458550 else 8)
        elif address==0x30000120:
            row=self.objects[obj].copy();row.update(x=self.arg(0),y=self.arg(1));self.layers.append(row);self.ret(12)
        elif address==0x456c20:
            self.frames.append({'at':self.clock,'layers':self.layers});self.layers=[];self.ret()
        elif address==0x30000100:
            self.clock+=self.arg(0);self.ret(4)
        elif address==0x30000110:
            self.clock+=16;self.ret(value=self.clock)
        elif address==0x45a440:self.ret(value=1)
        elif address==0x458d90:self.ret(8,value=1)
        elif address in [0x458c00,0x458c30]:self.ret()
        elif address in [0x459b60,0x459a20]:self.ret(4 if address==0x459b60 else 16,value=1)
        elif address==0x45a330:
            self.audio[obj]=resource(o.cstring(vm,self.arg(1)).decode('ascii'));self.ret(8)
        elif address==0x45a370:
            self.sounds.append({'at':self.clock,'resource':self.audio[obj],'durationMs':duration_ms(self.audio[obj])});self.ret(4)
        elif address==0x40e660:
            self.numbers.append({'x':self.arg(0),'y':self.arg(1),'paletteIndex':self.arg(2),'value':self.arg(3)});self.ret()
        elif address==0x4104e0:
            # The common center-opening routine has its own exact nine-step
            # implementation; record its original call rather than its blitter.
            self.opening={'x':self.arg(0),'y':self.arg(1),'transparent':self.arg(2),'delayMs':self.arg(3)};self.ret()
        elif address in [0x458760,0x458b20,0x458750,0x459770]:self.ret(4)
        elif address in [0x4585c0,0x4584f0,0x458860,0x45a3e0]:self.ret()
        else:return super().hook(vm,address,size,_)

def main():
    levels=[]
    for mode in [0,1]:
        m=Presentation();m.call(0x424ae0,[mode]);levels.append({'resources':m.resources,'opening':m.opening,'frames':m.frames,'sounds':m.sounds,'numbers':m.numbers})
    attach=[]
    configurations=[(stage,None) for stage in range(7)]+[(2,index) for index in range(4)]
    for stage,travel_index in configurations:
        for traveling in [travel_index is not None]:
            for sex in [0,1]:
                for god in range(5):
                    m=Presentation();o.put(m.vm,0x4b649e,stage,2);o.put(m.vm,0x4b6498,sex,2);o.put(m.vm,0x4b64ac,traveling);o.put(m.vm,0x4b51ac,travel_index or 0)
                    ptr=0x200e0000;o.put(m.vm,ptr+8,god,2)
                    m.call(0x41ea10,this=ptr)
                    attach.append({'stage':stage,'traveling':traveling,'travelIndex':travel_index,'sex':sex,'spirit':god,'resources':m.resources,'sounds':m.sounds,'frames':m.frames})
    leaves=[]
    for stage in [3,5,6]:
        for god in range(5):
            for facing in range(4):
                m=Presentation();o.put(m.vm,0x4b649e,stage,2);o.put(m.vm,0x4b5160,facing)
                ptr=0x200e0000;o.put(m.vm,ptr+8,god,2);o.put(m.vm,ptr+0xe,1,1)
                m.call(0x41e540,this=ptr)
                m.call(0x420030,this=ptr)
                leaves.append({'stage':stage,'spirit':god,'facing':facing,'resources':m.resources,'sounds':m.sounds,'frames':m.frames})
    result={'leave':leaves,'sourceSha256':o.hashlib.sha256(o.SOURCE.read_bytes()).hexdigest(),'method':__doc__,'levels':levels,'attach':attach}
    (o.ROOT/'framework/data/catalog/native-map-events.json').write_text(json.dumps(result,ensure_ascii=False,indent=2)+'\n',encoding='utf8')
    print(f'Extracted {len(levels)} level panels and {len(attach)} attachment sequences')
if __name__=='__main__':main()

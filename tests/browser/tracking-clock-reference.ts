// Absolute deadlines on the 50 native per-slot objects plus the two reveal
// objects. This model never reads product animation state or scene sprites.
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
type Json=Record<string,any>;
export interface ClockPose {slot:number;resource:string;frame:number;x:number;y:number;owner:number|null}
interface Clock {frame:number;last:number;initial:boolean;period:number;frames:number}
const evidence=JSON.parse(readFileSync('tests/fixtures/original-tracking-clock-ownership.json','utf8'));
const names=['gbu01','gbu02','gbu09','gbu03','gbu10','gbu07','gbu08','gbu04','gbu05','gbu06'];
const media=new Map<string,Json>(evidence.actorMedia.map((m:Json)=>[m.resource,m]));
const resource=(name:string):string=>'install/gbs/'+name+'.flc';
export class ActorClockReference {
 now=1_000_000;transformed=false;
 native=new Map<string,Clock>();legacy=new Map<number,{resource:string;frame:number;elapsed:number;finished:boolean}>();
 constructor(){for(let i=0;i<5;i++)for(const name of names)this.create(resource(name),i);for(const name of ['gbu12','gbn02'])this.create(resource(name),null);this.jump(resource('gbu12'),null);}
 private key(r:string,owner:number|null):string{return String(owner)+':'+r;}
 private create(r:string,owner:number|null):void{const m=media.get(r)!;assert.ok(m);this.native.set(this.key(r,owner),{frame:0,last:0,initial:true,period:m.intervalMs,frames:m.frames});}
 private jump(r:string,owner:number|null):void{this.native.get(this.key(r,owner))!.frame=0;}
 wait(ms:number):void{this.now+=ms;for(const c of this.legacy.values())c.elapsed+=ms;}
 private draw(ms:number,objects:{slot:number;resource:string;x:number;y:number;owner:number|null}[]):{native:ClockPose[];legacy:ClockPose[]}{
  this.now+=ms;const native:ClockPose[]=[],legacy:ClockPose[]=[];
  for(const p of objects){const m=media.get(p.resource)!,c=this.native.get(this.key(p.resource,p.owner))!;assert.ok(c);
   if(this.now-c.last>c.period){c.last=this.now;if(c.initial)c.initial=false;else c.frame=(c.frame+1)%c.frames;}
   native.push({...p,frame:c.frame});let wrong=this.legacy.get(p.slot);const once=p.resource===resource('gbu12');
   if(!wrong||wrong.resource!==p.resource){wrong={resource:p.resource,frame:0,elapsed:0,finished:false};this.legacy.set(p.slot,wrong);}
   else if(!wrong.finished){wrong.elapsed+=ms;if(wrong.elapsed>m.intervalMs){wrong.elapsed=0;wrong.frame=(wrong.frame+1)%m.frames;if(once&&wrong.frame===m.frames-1)wrong.finished=true;}}
   legacy.push({...p,frame:wrong.frame});
  }
  return{native,legacy};
 }
 reveal(ms:number,step:number,target:number):{native:ClockPose[];legacy:ClockPose[]}{
  const p=Array.from({length:5},(_,i)=>{const x=460+i*70-(step-1),special=i===target&&!this.transformed,name=special?(x<561?'gbu12':'gbn02'):'gbu02';return{slot:i,resource:resource(name),x,y:special?200:220,owner:special?null:i};});
  const out=this.draw(ms,p);if(out.native.some(p=>p.resource===resource('gbu12')&&p.frame===16))this.transformed=true;return out;
 }
 standing():{native:ClockPose[];legacy:ClockPose[]}{return this.draw(0,Array.from({length:5},(_,i)=>({slot:i,resource:resource('gbu01'),x:140+i*70,y:220,owner:i})));}
 motion(ms:number,phase:string,objects:Json[]):{native:ClockPose[];legacy:ClockPose[]}{
  return this.draw(ms,objects.map((o,i)=>({slot:i,resource:resource(names[o.sprite]!),x:o.x,y:o.y,owner:phase==='settle'&&o.sprite===0?o.destination:i})));
 }
}

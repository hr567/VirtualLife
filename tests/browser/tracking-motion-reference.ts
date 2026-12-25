// Static-instruction reference: horizontal lattice reflection, vertical
// triangle waves and closed-form settling, independent of the Rust tick loop.
import assert from 'node:assert/strict';
type Json=Record<string,any>;
const clone=<T>(v:T):T=>JSON.parse(JSON.stringify(v));
const mod=(x:number,n:number):number=>(x%n+n)%n;
function horizontal(x:number,dir:number,steps:number):[number,number]{
 const low=mod(x,6)||6,high=low+6*Math.floor((639-low)/6),n=(high-low)/6,length=2*(n+1),i=(x-low)/6;
 const p=mod((dir===3?2*n+1-i:i)+steps,length);
 return[low+(p<=n?p:2*n+1-p)*6,p<=n?4:3];
}
function vertical(y:number,dir:number,steps:number):[number,number]{
 if(dir===0)return[y,0];const low=-2,n=81,length=162,i=(y-low)/6,p=mod((dir<0?length-i:i)+steps,length);
 return[low+(p<=n?p:length-p)*6,p>0&&p<=n?1:-1];
}
const approach=(start:number,end:number,steps:number):number=>end+Math.sign(start-end)*Math.max(Math.abs(start-end)-6*steps,0);
export function geometry(g:Json):Json{
 return{phase:g.phase,phaseElapsedMs:g.phaseElapsedMs,idleElapsedMs:g.idleElapsedMs,target:g.target,
  exitDirection:g.exitDirection,exitVerticalDirection:g.exitVerticalDirection,
  objects:g.objects.map((o:Json)=>({x:o.x,y:o.y,sprite:o.sprite,verticalDirection:o.verticalDirection,settled:o.settled,destination:o.destination}))};
}
export class MotionReference {
 phase='shuffleWait';elapsed=0;idle=0;round:number;target:number;revealed:number;rng:Json;initial:Json[];objects:Json[];draw:Json[];drawPhase='memorize';
 shuffleSteps=0;settleSteps=0;settleStart:Json[]=[];exitDirection=2;exitVerticalDirection=0;
 constructor(before:Json,rng:Json){
  this.rng=clone(rng);this.round=before.round;this.revealed=before.revealedTarget;this.target=this.rand()%5;
  this.initial=before.objects.map((o:Json,i:number)=>({...clone(o),destination:i===this.revealed?this.target:i===this.target?this.revealed:i,sprite:this.rand()%2+3,verticalDirection:this.rand()%3-1,settled:false,settleStarted:false}));
  assert.ok(this.initial.every(o=>o.y===220&&o.x>=1&&o.x<=639));this.objects=clone(this.initial);this.draw=clone(before.objects);
 }
 private rand():number{this.rng.state=(Math.imul(this.rng.state,0x343fd)+0x269ec3)>>>0;this.rng.draws++;return(this.rng.state>>>16)&0x7fff;}
 private shuffled(n:number):Json[]{return this.initial.map(o=>{const[x,sprite]=horizontal(o.x,o.sprite,n),[y,direction]=vertical(o.y,o.verticalDirection,n);return{...clone(o),x,y,sprite,verticalDirection:direction};});}
 private settled(n:number):Json[]{return this.settleStart.map(o=>{
  const endX=140+o.destination*70,x=approach(o.x,endX,n),y=approach(o.y,220,n),done=x===endX&&y===220;
  return{...clone(o),x,y,sprite:done?0:o.x<endX?4:3,settled:done,settleStarted:n>0};
 });}
 step(ms:number):void{
  this.elapsed+=ms;
  if(this.phase==='shuffleWait'){
   if(this.elapsed>=1000){this.phase='shuffle';this.elapsed=0;this.draw=clone(this.initial);this.drawPhase='shuffle';this.shuffleSteps=1;this.objects=this.shuffled(1);}return;
  }
  if(this.phase==='shuffle'){
   this.draw=clone(this.objects);this.drawPhase='shuffle';this.objects=this.shuffled(++this.shuffleSteps);
   if(this.elapsed>=4000){this.phase='settle';this.elapsed=0;this.settleStart=clone(this.objects);}return;
  }
  if(this.phase==='settle'){
   this.draw=clone(this.objects);this.drawPhase='settle';this.objects=this.settled(++this.settleSteps);
   if(this.objects.every(o=>o.settled)){this.objects.sort((a,b)=>a.destination-b.destination);this.phase='choose';this.elapsed=0;this.idle=0;this.exitDirection=this.rand()%2+2;this.exitVerticalDirection=this.rand()%3-1;}return;
  }
  if(this.phase==='choose'){this.idle+=ms;this.draw=clone(this.objects);this.drawPhase='choose';assert.ok(this.idle<6000,'reference covers the first choose wait before idle RNG');return;}
  throw Error(this.phase);
 }
 snapshot():Json{return geometry({phase:this.phase,phaseElapsedMs:this.elapsed,idleElapsedMs:this.idle,target:this.target,exitDirection:this.exitDirection,exitVerticalDirection:this.exitVerticalDirection,objects:clone(this.objects)});}
}

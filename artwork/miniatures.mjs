// Mesh authoring coordinates are in logical pixels, with Y pointing upwards.
// Bake face colours into one geometry per prefab to allow instanced drawing.
import { BoxGeometry, Color, CylinderGeometry, Float32BufferAttribute, Group, Mesh, MeshStandardMaterial } from 'three';
import { mergeGeometries } from 'three/addons/utils/BufferGeometryUtils.js';

export function miniatures() {
  const group = new Group();
  const material = new MeshStandardMaterial({vertexColors:true, flatShading:true, roughness:0.91});
  const parts = [];
  const put = (shape, x,y,z, hex, turn=0, tilt=0) => {
    const g = shape.toNonIndexed();
    g.deleteAttribute('uv');
    g.rotateZ(tilt).rotateY(turn).translate(x,y,z);
    const colors = [], color = new Color(hex);
    for (let i=0;i<g.attributes.position.count;i++) colors.push(color.r,color.g,color.b);
    g.setAttribute('color', new Float32BufferAttribute(colors,3));
    parts.push(g);
  };
  const box = (x,y,z,w,h,d,c,a=0,t=0) => put(new BoxGeometry(w,h,d),x,y,z,c,a,t);
  const ring = (x,y,z,top,bottom,h,c,n=12) => put(new CylinderGeometry(top,bottom,h,n),x,y,z,c);
  const save = name => {
    const obj = new Mesh(mergeGeometries(parts), material);
    obj.name = name; group.add(obj); parts.length = 0;
  };
  const ivory=0xffe5af, gold=0xedaf51, teal=0x266b6e, wood=0x965339, oak=0xc17c46, dark=0x423043;
  box(0,-6,0,94,10,94,0x967554,Math.PI/4);
  box(0,-1,0,92,4,92,ivory,Math.PI/4); save('paving');
  for (const [name, base, mid, light] of [
    ['tree',0x25684e,0x4e9e54,0x9fcd54],['maple',0xb14c38,0xf17b36,0xffcb57],
    ['blossom',0xce6582,0xffa2b5,0xffdbcb]]) {
    box(0,33,0,10,66,11,wood);
    for (const s of [-1,1]) box(10*s,42,0,7,34,7,oak,0,-s*.72);
    for (const [x,y,z,w] of [[0,58,0,63],[19,65,-12,40],[-19,69,9,38],[5,78,0,51],[-5,92,0,33]]) {
      box(x,y,z,w,21,w,base,.1); box(x,y+9,z,w+1,14,w+1,mid,.1);
      box(x-3,y+17,z-2,w-8,6,w-8,light,.1);
    }
    save(name);
  }
  for (const s of [-1,1]) {
    box(s*36,15,0,6,30,6,wood); box(s*36,30,0,7,3,7,ivory);
  }
  for (const y of [9,21]) box(0,y,0,82,5,4,oak); save('fence');
  for (const [x,z,c] of [[-9,-5,0xf66047],[8,-9,0xffb832],[0,10,0xfff3d5],[14,3,0xff7f94]]) {
    box(x,5,z,4,10,4,0x568a38); box(x,11,z,10,4,10,c,.45); box(x,14,z,4,3,4,gold);
  }
  save('flowers');
  for (const [x,z,h] of [[0,0,56],[-13,-3,37],[14,1,31]]) {
    box(x,h/2,z,10,h,10,0x469972); box(x-3,h/2,z+5,2,h,1,0x91d275);
    box(x,h,z,6,4,6,0xff7769);
  }
  save('cactus');
  for (let i=0;i<4;i++) ring(0,14+i*21,0,39-i*9,49-i*9,21,[0xb6693f,0xc37b49,0xe3995b,0xffc975][i],4);
  save('pyramid');
  ring(0,4,0,38,42,8,0x9a8f85); ring(0,10,0,39,39,8,ivory); ring(0,15,0,34,34,3,0x4ac9d1);
  ring(0,24,0,6,11,22,0xacc3b9); ring(0,36,0,25,9,9,ivory); ring(0,41,0,23,23,2,0x67e4e5);
  ring(0,47,0,3,6,13,gold); save('fountain');
  for(const [name,wall,roof,floors] of [
    ['cottage',ivory,0xdb603e,1],['school',0xffda9b,teal,2],['tower',0x7babae,0x466785,3],
    ['temple',0xc64231,teal,2],['shop',0xffc871,0xc55461,1],['ruin',0xb2aaa0,0x726981,1]]) {
    box(0,3,0,79,6,63,dark);
    for(let i=0;i<floors;i++){
      const y=6+i*36;
      box(0,y+18,0,72,36,57,wall);
      for (const s of [-1,1]){
        box(s*34,y+18,29,5,36,4,wood);
        box(s*22,y+18,29,16,20,3,wood);
        box(s*22,y+18,31,12,16,2,0x4782a0);
        box(s*22,y+18,32,2,17,2,ivory);
        box(s*22,y+20,32,12,2,2,ivory);
        for(const z of [-14,12]) {
          box(s*36,y+19,z,2,20,15,dark);
          box(s*37,y+19,z,2,16,11,0xffce7d);
        }
      }
      box(0,y+14,29,16,28,3,i?0x548aaa:wood);
      box(0,y+34,0,80,5,61,oak);
      if(name==='temple') box(0,y+35,0,96,5,76,teal);
    }
    const y=floors*36+7;
    if (name==='tower' || name==='ruin') {
      box(0,y,0,79,6,63,roof); box(15,y+6,-10,25,11,22,ivory);
    } else {
      for(let i=0;i<7;i++) box(0,y+4*i,0,86,5,69-i*10,roof);
      box(0,y+28,0,90,5,5,gold);
    }
    if (name==='shop') for(let i=-3;i<=3;i++) box(i*10,32,36,10,6,17,i%2?ivory:roof);
    save(name);
  }
  ring(0,32,0,2,3,64,teal,8); box(0,70,0,11,14,11,0xffdf86);
  ring(0,80,0,2,13,8,dark,4); ring(0,6,0,5,9,12,dark,6); save('lamp');
  for(const s of [-1,1]) for (const j of [-1,1]) box(26*s,9,13*j,5,18,5,teal);
  for (let i=0;i<4;i++) box(0,19,9*i-13,64,4,8,oak);
  for (let i=0;i<2;i++) box(0,27+9*i,-16,64,8,5,wood);
  save('bench');
  ring(0,24,0,39,39,48,0xffd480); ring(0,49,0,1,51,36,0xef5962);
  for(let i=0;i<8;i++){
    const a=i*Math.PI/4; box(39*Math.sin(a),26,39*Math.cos(a),14,45,4,0xf55a4e,a);
  }
  ring(0,74,0,2,2,16,wood); box(8,79,0,15,8,3,teal); save('tent');
  for (const [x,y,z,c] of [[-18,14,0,0xfc7162],[14,14,0,0x5db6d9],[-2,44,0,0xffbe37]]) {
    box(x,y,z,29,29,29,c);
    box(x,y,z+15,19,19,1,ivory); box(x,y,z+16,10,10,1,c,.0,.78);
  }
  save('blocks');
  // A spoke wheel for the night fair, and the park's pull-along block cart.
  for (const s of [-1,1]) box(s*16,32,0,6,77,9,teal,0,s*.45);
  for(let i=0;i<12;i++){
    const angle=i*Math.PI/6, x=Math.sin(angle), y=Math.cos(angle);
    box(x*25,65+y*25,0,2,50,3,ivory,0,-angle);
    box(x*49,65+y*49,0,27,4,5,gold,0,-angle);
    box(x*50,60+y*50,4,13,11,10,[0xff5489,0x82edda,0xffcb44][i%3]);
  }
  box(0,65,6,16,16,6,0xff7f9a,0,.785);save('wheel');
  box(0,18,0,91,10,46,0xff984a);
  for(const s of [-1,1]) {
    box(0,31,s*23,93,16,4,0xffd784);
    box(s*44,31,0,4,16,45,0xf47e43);
    box(67,33,s*13,58,4,4,wood,0,.38);
    for(const j of [-1,1]) {
      put(new CylinderGeometry(12,12,8,12).rotateX(Math.PI/2),j*30,12,s*26,0xdc4530);
      put(new CylinderGeometry(6,6,10,8).rotateX(Math.PI/2),j*30,12,s*26,gold);
    }
    for(const j of [-1,0,1]){
      const color=[0xf87733,0x289fb1,0xef5448][1+j];
      box(j*25,39,s*9,23,28,19,color);
      box(j*25,53,s*9,19,1,15,ivory);
      box(j*25,54,s*9,10,1,10,color,.785);
      box(j*25,45,s*19,6,8,1,ivory);
    }
  }
  box(92,44,0,6,6,42,teal); save('wagon');
  for (const s of [-1,1]) {
    box(s*18,36,0,9,72,12,0xd7cab6);
    for(const y of [4,62,69]) box(s*18,y,0,15,6,17,ivory);
  }
  box(0,76,0,61,9,22,0xbdaf99); box(0,82,0,65,4,25,ivory);save('columns');
  for(let i=0;i<6;i++)box(0,1,i*17,62,2,9,ivory);
  save('crossing');
  box(0,28,0,4,56,4,teal);box(0,60,0,14,32,9,dark);
  for(let i=0;i<3;i++)box(0,69-i*9,5,7,7,2,[0xff634a,gold,0x59df85][i]);
  save('signal');
  for(const [x,z,r] of [[0,0,34],[19,-4,22],[-18,8,20]]){
    ring(x,r*.33,z,r*.72,r,r*.66,0xac6944,7);
    ring(x,r*.78,z,r*.47,r*.73,r*.26,0xdf9d5a,7);
  }
  save('boulder');
  box(0,86,0,52,172,49,0x373250);
  box(0,174,0,47,7,45,0x5a4672);
  box(9,188,5,9,30,10,0x312746);
  box(9,204,5,5,5,5,0xf87a5c);
  for(let i=0;i<15;i++){
    const light=[0xfad381,0xff8e62,0x6673ad][i%3];
    box(0,i*11+6,25,i%3===0?31:46,4,1,light);
    for(const s of [-1,1]) box(s*26,i*11+6,0,1,4,42,light);
  }
  save('highrise');
  for (let i=0;i<5;i++) {
    put(new CylinderGeometry(4,4,50,7).rotateZ(Math.PI/2),0,5+i*3,(i%3-1)*10,i%2?wood:oak,(i-2)*.5);
  }
  save('logs');
  ring(0,10,0,16,22,20,wood,9); ring(0,21,0,14,16,2,ivory,9); save('stump');
  return group;
}

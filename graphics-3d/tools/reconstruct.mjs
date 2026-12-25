// Reconstruct colour from a palettised plate, in the game's sRGB space.
// The 2x output is centred at +/- 1/4 source pixel. Don't process each map
// tile separately: an edge on a tile boundary needs both sides of the edge.
function difference(p, a, b) {
  return Math.abs(p[a] - p[b]) + 2 * Math.abs(p[a+1] - p[b+1]) + Math.abs(p[a+2] - p[b+2]);
}

function descreen(p, w, h, strength) {
  const output = Buffer.allocUnsafe(p.length);
  for (let y=0; y<h; y++) {
    const up = y ? -3*w : 0, down = y+1<h ? 3*w : 0;
    for (let x=0, i=y*w*3; x<w; x++, i+=3) {
      const a = x ? i-3 : i, b = x+1<w ? i+3 : i;
      const c = i+up, d = i+down;
      // Detect oscillating residuals. Gradients are small in both directions
      // on a checkerboard, large across a contour, and small along a thin line.
      const dx = difference(p,a,b), dy = difference(p,c,d);
      const local = difference(p,i,a)+difference(p,i,b)+difference(p,i,c)+difference(p,i,d);
      const ripple = Math.max(0, local-2*(dx+dy));
      const checker = ripple / (ripple+dx+dy+64);
      const isolated = Math.min(difference(p,i,a+up),difference(p,i,a+down),
                                difference(p,i,b+up),difference(p,i,b+down));
      const keepLine = 1 - Math.min(1,Math.max(dx,dy)/180) * (1-checker);
      const denoise = strength * keepLine * Math.min(.96,.54+checker*.65) *
        (1 - Math.min(1,isolated/280)*.8);
      for (let k=0; k<3; k++) {
        const mean = (4*p[i+k]+2*(p[a+k]+p[b+k]+p[c+k]+p[d+k])+
          p[a+up+k]+p[a+down+k]+p[b+up+k]+p[b+down+k])/16;
        output[i+k] = Math.round(p[i+k]+denoise*(mean-p[i+k]));
      }
    }
  }
  return output;
}

// Estimate local tone from four overlapping 3x3 neighbourhoods. Limit the
// change at high-contrast pixels to protect a one-pixel line. Low variance
// windows win on a clean edge, while all four contribute
// on dither. This pass is reserved for backgrounds, never type or sprites.
function tone(p,w,h,amount) {
  const out=Buffer.from(p);
  const row=w*3;
  const moments=new Float64Array(5*w*h);
  for(let y=1;y<h-1;y++) for(let x=1;x<w-1;x++){
    const i=y*w+x;
    let r=0,g=0,b=0,sq=0;
    for(let j=-row;j<=row;j+=row) for(let a=3*i+j-3;a<=3*i+j+3;a+=3){
      const red=p[a],green=p[a+1],blue=p[a+2];
      r+=red;g+=green;b+=blue;sq+=red*red+2*green*green+blue*blue;
    }
    const variance=Math.max(0,(sq-(r*r+2*g*g+b*b)/9)/36);
    const m=i*5;
    moments[m]=r/9; moments[m+1]=g/9; moments[m+2]=b/9;
    moments[m+3]=1/(240+variance)**2;
    moments[m+4]=variance;
  }
  const shifts=[-w-1,-w+1,w-1,w+1];
  for(let y=2;y<h-2;y++) for(let x=2;x<w-2;x++){
    const i=y*w+x;
    let r=0,g=0,b=0,sum=0;
    for(let j=0;j<4;j++){
      const m=(i+shifts[j])*5;
      const dr=p[i*3]-moments[m],dg=p[i*3+1]-moments[m+1],db=p[i*3+2]-moments[m+2];
      const weight=moments[m+3]/(1+(dr*dr+dg*dg*2+db*db)/(2000+4*moments[m+4]));
      r+=moments[m]*weight;g+=moments[m+1]*weight;b+=moments[m+2]*weight;sum+=weight;
    }
    const k=i*3;
    const gap=(Math.abs(p[k]-r/sum)+2*Math.abs(p[k+1]-g/sum)+Math.abs(p[k+2]-b/sum))*.25;
    const strength=amount/(1+(gap/55)**3);
    out[k]=Math.round(p[k]+strength*(r/sum-p[k]));
    out[k+1]=Math.round(p[k+1]+strength*(g/sum-p[k+1]));
    out[k+2]=Math.round(p[k+2]+strength*(b/sum-p[k+2]));
  }
  return out;
}

export function reconstruct(input, w, h, style) {
  const clean = style==='line' ? input : descreen(input,w,h,style==='scene'?1:.75);
  const p = style==='map'||style==='scene' ? tone(clean,w,h,style==='map' ? .54 : .47) : clean;
  const result = Buffer.allocUnsafe(w*h*12);
  for (let y=0; y<h; y++) {
    const up = y ? -3*w : 0, down = y+1<h ? 3*w : 0;
    for (let x=0, i=y*w*3; x<w; x++, i+=3) {
      const left = x ? i-3 : i, right = x+1<w ? i+3 : i;
      const dx = difference(p,left,right), dy = difference(p,i+up,i+down);
      const edge = Math.min(1, Math.min(dx,dy)/96);
      for (let sy=0; sy<2; sy++) {
        const v = sy ? down : up, b=i+v;
        for (let sx=0; sx<2; sx++) {
          const a = sx ? right : left, c=a+v, o=((2*y+sy)*2*w+2*x+sx)*3;
          // Interpolate across the shorter colour diagonal. On outlines use
          // the opposite diagonal to round corners without widening the stroke.
          const ac = difference(p,a,b), bd = difference(p,i,c);
          const diag = edge*(bd-ac)/(ac+bd+32);
          const slope = style==='line' ? .135 : .191;
          const side = slope + diag*.106;
          const far = .048*(1-Math.abs(diag));
          for (let k=0; k<3; k++) {
            const centre=p[i+k];
            const smooth = centre + side*(p[a+k]+p[b+k]-2*centre) + far*(p[c+k]-centre);
            const detail = (4*centre-p[left+k]-p[right+k]-p[i+up+k]-p[i+down+k])*.039;
            result[o+k] = Math.max(0,Math.min(255,Math.round(smooth+Math.max(-6,Math.min(6,detail)))));
          }
        }
      }
    }
  }
  return result;
}

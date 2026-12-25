// Keys and offsets are produced by the build, never derived from a request.
// A Range header is relative to this asset, never to the surrounding pack.
export async function serveObject(request, bucket, item) {
  // During propagation an older Worker may not know the new asset URL yet.
  if (!item) return new Response('Not found',{status:404,headers:{'Cache-Control':'no-store'}});
  const {pack,start,length,hash,type} = item;
  if (!['GET','HEAD'].includes(request.method)) return new Response(null,{status:405,headers:{Allow:'GET, HEAD'}});
  const headers = new Headers({
    'Content-Type':type, 'Cache-Control':'public, max-age=31536000, immutable',
    'Accept-Ranges':'bytes', 'ETag':'"'+hash+'"', 'X-Content-Type-Options':'nosniff'
  });
  if (request.headers.get('if-none-match')===headers.get('etag')) return new Response(null,{status:304,headers});
  let offset=0, count=length, status=200;
  const range=request.headers.get('range');
  const validator=request.headers.get('if-range');
  if (range && (!validator || validator===headers.get('etag'))) {
    const match=/^bytes=(\d*)-(\d*)$/.exec(range);
    const first=match?.[1], last=match?.[2];
    offset=first ? Number(first) : Math.max(0,length-Number(last));
    const end=first && last ? Math.min(Number(last),length-1) : length-1;
    if (!match || (!first && !last) || !Number.isSafeInteger(offset) || offset<0 || offset>end) {
      return new Response(null,{status:416,headers:{'Content-Range':'bytes */'+length}});
    }
    count=end-offset+1; status=206;
    headers.set('Content-Range','bytes '+offset+'-'+end+'/'+length);
  }
  headers.set('Content-Length',String(count));
  if(request.method==='HEAD') return new Response(null,{status,headers});
  const object=await bucket.get(pack,{range:{offset:start+offset,length:count}});
  if(!object) return new Response('Resource unavailable',{status:503,headers:{'Cache-Control':'no-store'}});
  return new Response(object.body,{status,headers});
}

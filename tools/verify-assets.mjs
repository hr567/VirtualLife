import { createHash } from 'node:crypto';
import { createReadStream } from 'node:fs';
import { lstat, open, readFile, readdir } from 'node:fs/promises';
import path from 'node:path';
import { pathToFileURL } from 'node:url';

const LFS_HEADER = 'version https://git-lfs.github.com/spec/v1';
const LIMIT = 1_000_000_000;
const MIB = 1024 * 1024;
const SHELL_LIMIT = 64 * MIB;
const WASM_LIMIT = 48 * MIB;

export function checkShell(sizes) {
  let shellBytes = 0, wasmBytes = 0;
  for (const [name, bytes] of sizes) {
    if (/^(manual|assets\/(styles|game))\//.test(name)) throw new Error('Optional resource in shell: ' + name);
    if (name.endsWith('.wasm')) wasmBytes += bytes;
    shellBytes += bytes;
  }
  if (wasmBytes > WASM_LIMIT || shellBytes > SHELL_LIMIT) {
    throw new Error('Startup budget exceeded: shell=' + shellBytes + '/' + SHELL_LIMIT + ', wasm=' + wasmBytes + '/' + WASM_LIMIT);
  }
  return { shellBytes, wasmBytes, shellLimit: SHELL_LIMIT, wasmLimit: WASM_LIMIT };
}

export function localPath(root, relative) {
  if (typeof relative !== 'string' || !relative || relative.includes('\\') ||
      relative.includes(':') || relative.startsWith('/') || relative.split('/').some(part => !part || part === '.' || part === '..')) {
    throw new Error(`Unsafe artifact path: ${relative}`);
  }
  const absolute = path.resolve(root, relative);
  if (!absolute.startsWith(path.resolve(root) + path.sep)) throw new Error(`Artifact escapes root: ${relative}`);
  return absolute;
}

async function fileInfo(file) {
  const info = await lstat(file);
  if (!info.isFile() || info.isSymbolicLink() || info.nlink > 1) throw new Error(`Artifact must be a regular unlinked file: ${file}`);
  const handle = await open(file, 'r');
  try {
    const header = Buffer.alloc(LFS_HEADER.length);
    await handle.read(header, 0, header.length, 0);
    if (header.toString('utf8') === LFS_HEADER) throw new Error(`Unresolved Git LFS pointer: ${file}`);
  } finally { await handle.close(); }
  return info;
}

async function hashFile(file) {
  const hash = createHash('sha256');
  for await (const chunk of createReadStream(file)) hash.update(chunk);
  return hash.digest('hex');
}

async function walk(root, relative = '') {
  const files = [];
  for (const entry of await readdir(path.join(root, relative), { withFileTypes: true })) {
    const child = relative ? `${relative}/${entry.name}` : entry.name;
    if (entry.isSymbolicLink()) throw new Error(`Symbolic link in artifact: ${child}`);
    if (entry.isDirectory()) files.push(...await walk(root, child));
    else files.push(child);
  }
  return files;
}

export async function verifyStyles(root) {
  const read = async relative => JSON.parse(await readFile(localPath(root,relative),'utf8'));
  const styles=await read('assets/styles/manifest.json');
  if(styles.version!==2 || !styles.resources || !Array.isArray(styles.objects)) throw new Error('Unsupported style catalog');
  const byHash=new Map();
  for(const object of styles.objects) {
    const {sha256,bytes,path:relative}=object;
    if(!/^[a-f0-9]{64}$/.test(sha256) || byHash.has(sha256)
      || !relative.startsWith('assets/styles/objects/'+sha256.slice(0,2)+'/'+sha256+'.')
      || !/\.(json|glb|webp|mask)$/.test(relative)) throw new Error('Invalid style address '+relative);
    const file=localPath(root,relative);
    if(!bytes || (await fileInfo(file)).size!==bytes || await hashFile(file)!==sha256) {
      throw new Error('Invalid style bytes '+relative);
    }
    byHash.set(sha256,relative);
  }
  const resolve=(id,extension)=>{
    const item=byHash.get(styles.resources[id]?.sha256);
    if(!item?.endsWith('.'+extension)) throw new Error('Missing '+extension+' for '+id);
    return item;
  };
  const kit=await readFile(localPath(root,resolve('kit','glb')));
  if(kit.toString('ascii',0,4)!=='glTF' || kit.readUInt32LE(8)!==kit.length) throw new Error('Bad model kit');
  const names=new Set(JSON.parse(kit.toString('utf8',20,20+kit.readUInt32LE(12))).nodes.map(node=>node.name));
  const maps=(await read('assets/catalog/maps.json')).maps;
  if(maps.length!==8 || !names.has('paving')) throw new Error('Missing world geometry');
  for(const map of maps) {
    const layout=await read(resolve('map/'+map.id,'json'));
    if(layout.id!==map.id || layout.ground.length*8!==map.dimensions.height
      || layout.ground.some(row=>row.length*8!==map.dimensions.width || /[^ ~.#]/.test(row))
      || layout.props.some(([name])=>!names.has(name))
      || layout.cells.length!==map.chips.length || map.chips.some(({row,column,eventId},i)=>{
        const [x,y,id]=layout.cells[i];
        return x!==map.chipOrigin.x+Math.floor(map.chipSize.width*(column+1)/2)-Math.floor((column+1)/2)
          || y!==map.chipOrigin.y+Math.floor(map.chipSize.height*(row+1)/2) || id!==eventId;
      })) throw new Error('Invalid model or event position on '+map.id);
  }
  const rules=await read('assets/catalog/rules.json');
  const events=(await read('assets/catalog/events.json')).backgrounds.records.map(r=>'event/'+r.text.toLowerCase());
  const summaries=rules.endingSummary.backgrounds.flat().map(s=>'summary/'+s.split('/').at(-1));
  const stages=rules.battle.rendering.backgrounds.map((_,i)=>'battle-'+i);
  if(new Set(events).size!==114 || new Set(summaries).size!==52 || stages.length!==9) throw new Error('Unexpected scene count');
  resolve('font','mask'); resolve('art/props','webp');
  const scenes=[...maps.map(m=>m.id),...stages,...events,...summaries,'menu','options','main-options','profile','choice','final',
    'tracking','gas','hammer','fist','fire','firebee','spiritSlots'];
  for(const id of scenes){
    resolve('art/'+id,'webp');
    const layout=await read(resolve('map/'+id,'json'));
    if(layout.id!==id || !layout.props?.length || layout.props.some(([name,...pose])=>!names.has(name)||pose.length!==4||!pose.every(Number.isFinite))) throw new Error('Invalid model for '+id);
    if(id.includes('/') && (typeof layout.place!=='string'||!layout.place||!layout.title||!Number.isInteger(layout.prop)||layout.prop<0||layout.prop>=12||layout.variant!==(id.startsWith('event/')?events:summaries).indexOf(id))) throw new Error('Invalid variant '+id);
  }
  for(const id of Object.keys(styles.resources)) {
    if(!byHash.has(styles.resources[id].sha256)) throw new Error('Unresolved style resource '+id);
  }
  return {objects:byHash.size,scenes:scenes.length,variants:events.length+summaries.length,maps:maps.length,models:names.size,events:maps.reduce((n,m)=>n+m.chips.length,0)};
}

export async function verifyAssets(root, { published = false, cloud = false } = {}) {
  root = path.resolve(root);
  await fileInfo(localPath(root, 'assets/manifest.json'));
  const manifest = JSON.parse(await readFile(localPath(root, 'assets/manifest.json'), 'utf8'));
  if (manifest.formatVersion !== 1 || !Array.isArray(manifest.objects) || !manifest.resources) throw new Error('Unsupported resource manifest');
  const byHash = new Map();
  const paths = new Set();
  for (const object of manifest.objects) {
    if (!/^[a-f0-9]{64}$/.test(object.sha256) || byHash.has(object.sha256)) throw new Error('Invalid or duplicate object hash');
    if (!object.path.startsWith(`assets/game/objects/${object.sha256.slice(0, 2)}/${object.sha256}.`) || paths.has(object.path)) throw new Error(`Invalid content address: ${object.path}`);
    if (!Number.isSafeInteger(object.bytes) || object.bytes < 1) throw new Error(`Invalid object size: ${object.path}`);
    byHash.set(object.sha256, object);
    paths.add(object.path);
  }
  let cursor = 0;
  let storedBytes = 0;
  await Promise.all(Array.from({ length: 8 }, async () => {
    while (cursor < manifest.objects.length) {
      const object = manifest.objects[cursor++];
      const file = localPath(root, object.path);
      const info = await fileInfo(file);
      if (info.size !== object.bytes) throw new Error(`Wrong resource length: ${object.path}`);
      if (await hashFile(file) !== object.sha256) throw new Error(`Wrong resource SHA-256: ${object.path}`);
      if (object.derivedFrom && !byHash.has(object.derivedFrom)) throw new Error(`Missing derived resource source: ${object.path}`);
      storedBytes += info.size;
    }
  }));
  for (const [id, resource] of Object.entries(manifest.resources)) {
    if (!byHash.has(resource.sha256)) throw new Error(`Missing object for ${id}`);
    if (/\.(exe|dll|cab)$/i.test(id)) throw new Error(`Local executable or installer in public resource set: ${id}`);
    if (resource.derivedFrom && !manifest.resources[resource.derivedFrom]) throw new Error(`Unknown derived source for ${id}`);
  }
  if (manifest.statistics.resourceCount !== Object.keys(manifest.resources).length ||
      manifest.statistics.uniqueObjectCount !== byHash.size || manifest.statistics.storedBytes !== storedBytes) throw new Error('Manifest statistics disagree with verified resources');
  const derivedResourceCount = Object.keys(manifest.resources).filter(id => id.startsWith('derived/')).length;
  if ((manifest.statistics.derivedResourceCount ?? 0) !== derivedResourceCount) throw new Error(`Manifest derivedResourceCount must equal ${derivedResourceCount} derived/ resources`);
  for (const catalog of new Set([...Object.values(manifest.catalogs), 'assets/catalog/rules.json'])) {
    await fileInfo(localPath(root, catalog));
    JSON.parse(await readFile(localPath(root, catalog), 'utf8'));
  }
  let totalBytes = storedBytes;
  let fileCount = byHash.size;
  let styles;
  let startup;
  if (published) {
    const files = await walk(root);
    totalBytes = 0;
    fileCount = files.length;
    for (const relative of files) {
      if (/\.(exe|dll|cab|pdb|gpr|asm)$/i.test(relative) || relative.startsWith('research/')) throw new Error(`Local research file in published output: ${relative}`);
      totalBytes += (await fileInfo(localPath(root, relative))).size;
    }
    const shell = JSON.parse(await readFile(localPath(root, 'shell-files.json'), 'utf8'));
    if (!Array.isArray(shell) || !shell.includes('index.html') || !shell.some(file => file.endsWith('.wasm'))) throw new Error('Application shell is missing index.html or WebAssembly');
    if (new Set(shell).size !== shell.length) throw new Error('Duplicate application shell entries');
    startup = checkShell(await Promise.all(shell.map(async name => [name, (await fileInfo(localPath(root, name))).size])));
    if (cloud || files.includes('assets/styles/manifest.json')) styles=await verifyStyles(root);
    const serviceWorker = await readFile(localPath(root, 'sw.js'), 'utf8');
    if (serviceWorker.includes('__BUILD_ID__')) throw new Error('Service Worker build version was not injected');
  }
  if (!cloud && totalBytes >= LIMIT) throw new Error(`Pages artifact exceeds budget: ${totalBytes} >= ${LIMIT}`);
  return { root, resources: Object.keys(manifest.resources).length, objects: byHash.size, storedBytes, fileCount, totalBytes, budgetBytes: cloud?null:LIMIT, published, styles, startup };
}

if (process.argv[1] && import.meta.url === pathToFileURL(path.resolve(process.argv[1])).href) {
  const published = process.argv.includes('--dist');
  const rootFlag = process.argv.indexOf('--root');
  const root = rootFlag === -1 ? (published ? 'dist' : '.') : process.argv[rootFlag + 1];
  verifyAssets(root, { published,cloud:process.argv.includes('--cloud') }).then(result => console.log(JSON.stringify(result, null, 2))).catch(error => { console.error(error.message); process.exitCode = 1; });
}

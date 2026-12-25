"""Observe native BMP-to-8-bit-surface translations at their construction palettes.

FUN_004589c0 -> 0045cf40 LoadImageA(0x2010) -> 0045d150 StretchBlt.
This is the same fixed modern-Windows GDI baseline as export-status-gdi.py;
it does not claim a Win9x display capture. No window or display mode is changed.
"""
import ctypes as c
from ctypes import wintypes as w
import hashlib,json,platform,struct,sys
from pathlib import Path
ROOT=Path(__file__).resolve().parents[3]
import sys
sys.path.insert(0, str(ROOT / 'tools/resources'))
from source_paths import source_path
if sys.platform!='win32':raise SystemExit('Re-observation requires Windows GDI; normal builds use the saved fixture.')
manifest=json.loads((ROOT/'framework/data/manifest.json').read_text(encoding='utf8'))
objects={v['sha256']:v for v in manifest['objects']}
native=json.loads((ROOT/'framework/data/catalog/native-ui.json').read_text(encoding='utf8'))
school=json.loads((ROOT/'framework/data/catalog/native-school.json').read_text(encoding='utf8'))
rules=json.loads((ROOT/'framework/data/catalog/rules.json').read_text(encoding='utf8'))
digest=lambda v:hashlib.sha256(v).hexdigest()
def fnv32(data):
    result=2166136261
    for value in data:result=((result^value)*16777619)&0xffffffff
    return result
def path(resource):return source_path(objects[manifest['resources'][resource]['sha256']]['path'])
def palette(resource):
    raw=path(resource).read_bytes()
    out=bytearray([0,0,0,255]*256)
    if raw[:2]==b'BM':
        start=14+struct.unpack_from('<I',raw,14)[0];count=struct.unpack_from('<I',raw,46)[0]or 256
        for i in range(count):b,g,r,_=raw[start+i*4:start+i*4+4];out[i*4:i*4+4]=bytes([r,g,b,255])
    else:
        start=128
        while struct.unpack_from('<H',raw,start+4)[0]!=0xf1fa:start+=struct.unpack_from('<I',raw,start)[0]
        count=struct.unpack_from('<H',raw,start+6)[0];start+=16
        for _ in range(count):
            size,kind=struct.unpack_from('<IH',raw,start);cursor=start+6
            if kind in (4,11):
                packets=struct.unpack_from('<H',raw,cursor)[0];cursor+=2;index=0
                for _ in range(packets):
                    index+=raw[cursor];colors=raw[cursor+1]or 256;cursor+=2
                    assert index+colors<=256
                    for _ in range(colors):
                        rgb=raw[cursor:cursor+3];cursor+=3
                        out[index*4:index*4+3]=bytes(v<<2 if kind==11 else v&0xfc for v in rgb);index+=1
            start+=size
    return out
user=c.WinDLL('user32',use_last_error=True);gdi=c.WinDLL('gdi32',use_last_error=True)
user.LoadImageA.argtypes=[w.HINSTANCE,c.c_char_p,w.UINT,c.c_int,c.c_int,w.UINT];user.LoadImageA.restype=w.HANDLE
gdi.CreateCompatibleDC.argtypes=[w.HDC];gdi.CreateCompatibleDC.restype=w.HDC
gdi.SelectObject.argtypes=[w.HDC,w.HGDIOBJ];gdi.SelectObject.restype=w.HGDIOBJ
gdi.CreateDIBSection.argtypes=[w.HDC,c.c_void_p,w.UINT,c.POINTER(c.c_void_p),w.HANDLE,w.DWORD];gdi.CreateDIBSection.restype=w.HBITMAP
gdi.StretchBlt.argtypes=[w.HDC,c.c_int,c.c_int,c.c_int,c.c_int,w.HDC,c.c_int,c.c_int,c.c_int,c.c_int,w.DWORD];gdi.StretchBlt.restype=w.BOOL
gdi.DeleteObject.argtypes=[w.HGDIOBJ];gdi.DeleteDC.argtypes=[w.HDC]
def translate(resource,target):
    raw=path(resource).read_bytes();width,height=struct.unpack_from('<ii',raw,18);assert height>0 and struct.unpack_from('<HI',raw,28)==(8,0)
    pitch=(width+3)&~3;start=struct.unpack_from('<I',raw,10)[0]
    original=b''.join(raw[start+y*pitch:start+y*pitch+width]for y in reversed(range(height)))
    source=user.LoadImageA(None,str(path(resource)).encode('mbcs'),0,0,0,0x2010)
    if not source:raise c.WinError(c.get_last_error())
    source_dc=gdi.CreateCompatibleDC(None);old_source=gdi.SelectObject(source_dc,source)
    bgr=bytes(v for i in range(256)for v in [target[i*4+2],target[i*4+1],target[i*4],0])
    info=c.create_string_buffer(struct.pack('<IiiHHIIiiII',40,width,-height,1,8,0,0,0,0,256,0)+bgr)
    bits=c.c_void_p();destination=gdi.CreateDIBSection(None,info,0,c.byref(bits),None,0)
    if not destination:raise c.WinError(c.get_last_error())
    destination_dc=gdi.CreateCompatibleDC(None);old_destination=gdi.SelectObject(destination_dc,destination)
    try:
        if not gdi.StretchBlt(destination_dc,0,0,width,height,source_dc,0,0,width,height,0xcc0020):raise c.WinError(c.get_last_error())
        gdi.GdiFlush();mapped=b''.join(c.string_at(bits.value+y*pitch,width)for y in range(height))
        mapping={}
        for before,after in zip(original,mapped):
            assert before not in mapping or mapping[before]==after,'Translation is not index-deterministic'
            mapping[before]=after
        # FUN_00458b20 sets the numeric destination surface color key after
        # StretchBlt. It is not necessarily the source BMP's index 1.
        rgba=bytes(v for after in mapped for v in [*target[after*4:after*4+3],0 if after==1 else 255])
        black=bytes(v for after in mapped for v in ([0,0,0,255]if after==1 else list(target[after*4:after*4+4])))
        return {'sourceSha256':digest(raw),'indexMap':[[a,b]for a,b in sorted(mapping.items())],
                'width':width,'height':height,'destinationColorKey':1,
                'mappedIndicesSha256':digest(mapped),'rgbaSha256':digest(rgba),'colorKeyedBlackRgbaFnv32':fnv32(black)}
    finally:
        gdi.SelectObject(destination_dc,old_destination);gdi.DeleteObject(destination);gdi.DeleteDC(destination_dc)
        gdi.SelectObject(source_dc,old_source);gdi.DeleteObject(source);gdi.DeleteDC(source_dc)
def resources(value):
    if isinstance(value,dict):
        if 'resource'in value and value['resource'].endswith('.bmp'):yield value['resource']
        for v in value.values():yield from resources(v)
    elif isinstance(value,list):
        for v in value:yield from resources(v)
def resolve(resource):return resource if resource in manifest['resources']else'install/'+resource

if '--final-battle' in sys.argv or '--final-items' in sys.argv:
    reference = json.loads((ROOT/'tests/fixtures/final-battle-gdi-color-map.json').read_text(encoding='utf8'))
    exe = reference['nativeSource']['originalExe']
    assert digest((ROOT/exe['path']).read_bytes()) == exe['sha256']
    for asset in reference['sourceAssets']:
        assert digest(path(asset['resource']).read_bytes()) == asset['sha256']

    # 00443F16 installs XW02 indices 1..255 before the combat bitmap constructors.
    target = palette('install/endfight/xw02.flc')
    target[:4] = palette('install/endfight/pm0x01.bmp')[:4]
    assert digest(target) == reference['paletteRgbaSha256']
    resources_by_address = rules['finalBattle']['resourcesByAddress']
    combat_bitmaps = [
        resources_by_address[f'0x{address + index * 4:08x}']['resource']
        for address, count in [(0x495fc8, 10), (0x496100, 10), (0x4960f0, 4), (0x496128, 4), (0x4960c0, 1)]
        for index in range(count)
    ]
    assert len(set(combat_bitmaps)) == 29
    index_maps = {}
    for resource in combat_bitmaps:
        observed = translate(resource, target)
        assert observed['sourceSha256'] == manifest['resources'][resource]['sha256']
        index_maps[resource] = [[src, dst] for src, dst in observed['indexMap'] if src != dst]
    catalog = {
        'sourceSha256': exe['sha256'],
        'paletteRgbaSha256': digest(target),
        'indexMaps': index_maps,
    }
    destination = ROOT/'framework/data/catalog/native-final-battle-gdi.json'
    if '--check' in sys.argv:
        if json.loads(destination.read_text(encoding='utf8')) != catalog:
            raise SystemExit('Final battle GDI observations differ from the saved catalog')
    else:
        rows = ',\n'.join(f'    {json.dumps(resource)}: {json.dumps(indices, separators=(",", ":"))}'
                          for resource, indices in index_maps.items())
        output = f'{{\n  "sourceSha256": "{exe["sha256"]}",\n  "paletteRgbaSha256": "{digest(target)}",\n'
        output += f'  "indexMaps": {{\n{rows}\n  }}\n}}\n'
        destination.write_text(output, encoding='utf8')
    print(json.dumps({'images': len(index_maps), 'paletteRgbaSha256': digest(target)}))
    raise SystemExit(0)

if '--shell' in sys.argv:
    shell=json.loads((ROOT/'framework/data/catalog/native-shell.json').read_text(encoding='utf8'))
    options=rules['optionsRendering'];contexts={}
    back={'resource':options['back'][0]['resource'],'first':162,'last':190}
    menu={'background':{'resource':'install/bmp/pm0201.bmp'},'buttons':[{'resource':f'install/bmp/pm020{i}.bmp'}for i in range(2,6)],**shell['menu']}
    for kind,meta,base,sections in [
        ('menu',menu,'install/bmp/pm0201.bmp',[]),
        ('mainOptions',shell['mainOptions'],shell['mainOptions']['background']['resource'],[]),
        ('mainLoad',shell['mainLoad'],shell['mainLoad']['background']['resource'],[]),
        ('profileCursor',shell['cursors']['profile'],'install/bmp/pm0301.bmp',[]),
        ('options',{k:options[k]for k in ['background','buttons','cursor']},options['background']['resource'],[]),
        ('volume',options['volume'],options['background']['resource'],[back]),
        ('save',options['save'],options['background']['resource'],[back,{'resource':options['save']['confirm']['background']['resource'],'first':141,'last':158}]),
        ('load',options['load'],options['background']['resource'],[back,{'resource':options['load']['confirm']['background']['resource'],'first':141,'last':158}]),
        ('exit',options['exit'],options['background']['resource'],[back]),
    ]:
        target=palette(base)
        for part in sections:
            colors=palette(part['resource']);a=part['first']*4;b=(part['last']+1)*4;target[a:b]=colors[a:b]
        contexts[kind]={'basePalette':base,'targetPaletteSha256':digest(target),'targetPalette':list(target),'constructionSections':sections,
                        'displaySections':[back]if kind=='options'else sections,
                        'images':{r:translate(r,target)for r in sorted(set(resources(meta)))}}
    observed={'formatVersion':1,'sourceSha256':shell['sourceSha256'],'platform':platform.platform(),
        'method':'Original LoadImageA(0x2010) -> StretchBlt(SRCCOPY) into 8-bit DIB with construction-time primary palette.',
        'evidence':['0x00420ef0','0x00422740','0x00422ef0','0x00402e70','0x004032a0','0x00403510','0x00403c60','0x004043b0','0x004250d0','0x00456d30'],
        'savePaletteInstructionBytes':'689e000000 (push 158), 688d000000 (push 141), file pointer, call 0x456d30',
        'backPaletteInstructionBytes':'0x0040308c: 68be00000068a200000052e8343d0500 (backa.flc, first 162, last 190)',
        'contexts':contexts}
    destination=ROOT/'tests/fixtures/original-native-shell-gdi.json'
    if '--check'in sys.argv:
        if json.loads(destination.read_text(encoding='utf8'))!=observed:raise SystemExit('Native shell GDI observations differ from this Windows baseline')
    else:destination.write_text(json.dumps(observed,ensure_ascii=False,indent=2)+'\n',encoding='utf8')
    print(json.dumps({'contexts':len(contexts),'images':sum(len(v['images'])for v in contexts.values())}))
    raise SystemExit(0)

contexts={}
for kind in ['statShop','itemShop','equipmentWorkshop','career','school']:
    meta=school if kind=='school'else native[kind]
    background=meta['background']['resource']if kind in ['career','school']else meta['layers'][0]['resource']
    target=palette(background)
    # Original BMPs are constructed before 456dd0 installs FLC palettes. Do
    # not use the final display palette to emulate the earlier StretchBlt.
    sections=[v for v in meta.get('paletteSections',[])if v['resource'].endswith('.bmp')]
    for section in sections:
        colors=palette(section['resource']);a=section['first']*4;b=(section['last']+1)*4;target[a:b]=colors[a:b]
    images=set(resources({key:value for key,value in meta.items() if key!='growth'}))
    if kind!='school':images.update(resources(native['common']))
    if kind=='statShop':images.update(resolve(v['resource'])for stage in ['young','adult']for group in rules['statShops'][stage]for v in group)
    contexts[kind]={'targetPaletteSha256':digest(target),'targetPalette':list(target),
                    'constructionSections':sections,'images':{r:translate(r,target)for r in sorted(images)}}
# The growth digits are constructed after the shop has installed YES_A's
# palette range. The growth FLC decodes into its own surface without installing
# its private palette on the primary/back surfaces.
meta=native['statShop'];target=bytearray(contexts['statShop']['targetPalette'])
yes=next(v for v in meta['paletteSections']if v['resource'].endswith('.flc'))
colors=palette(yes['resource']);target[yes['first']*4:(yes['last']+1)*4]=colors[yes['first']*4:(yes['last']+1)*4]
contexts['statShopGrowth']={'targetPaletteSha256':digest(target),'targetPalette':list(target),
    'constructionSections':[*contexts['statShop']['constructionSections'],yes],
    'images':{r:translate(r,target)for r in (f'install/public/{i}.bmp' for i in range(10))}}
# 0043B040 restores the shop palette before 0043BF80 constructs the digits.
# The selected furniture FLC owns indices 2..141 at that point.
meta=native['itemShop']
base_palette=bytearray(contexts['itemShop']['targetPalette'])
yes=next(v for v in meta['paletteSections']if v['resource'].endswith('.flc'))
first,last=yes['first']*4,(yes['last']+1)*4
base_palette[first:last]=palette(yes['resource'])[first:last]
furniture_growth_digit_maps=[]
for furniture in rules['itemShop']['furniture']:
    target=base_palette[:]
    target[8:568]=palette(resolve(furniture['resource']))[8:568]
    mappings={}
    for digit in range(10):
        for source,dest in translate(f'install/public/{digit}.bmp',target)['indexMap']:
            assert source not in mappings or mappings[source]==dest
            mappings[source]=dest
    index_map=[list(pair) for pair in sorted(mappings.items())]
    index=furniture['index']
    if furniture_growth_digit_maps and furniture_growth_digit_maps[-1]['last']==index-1 and furniture_growth_digit_maps[-1]['indexMap']==index_map:
        furniture_growth_digit_maps[-1]['last']=index
    else:
        furniture_growth_digit_maps.append({'first':index,'last':index,'indexMap':index_map})
# FUN_0043cf70 creates the research icon buttons after FUN_0043cb10 and
# the initial yes animation palette (43d2c6), before research FLC 2..161.
meta=native['equipmentWorkshop'];target=bytearray(contexts['equipmentWorkshop']['targetPalette'])
yes=next(v for v in meta['paletteSections']if v['resource'].endswith('.flc'))
colors=palette(yes['resource']);target[yes['first']*4:(yes['last']+1)*4]=colors[yes['first']*4:(yes['last']+1)*4]
contexts['equipmentResearch']={'targetPaletteSha256':digest(target),'targetPalette':list(target),
    'constructionSections':[*contexts['equipmentWorkshop']['constructionSections'],yes],
    'images':{r:translate(r,target)for r in sorted(set(resolve(v['icon'])for v in rules['equipment']))}}
exe=(ROOT/'research/original/N2Game.exe').read_bytes();assert digest(exe)==native['sourceSha256']
pe=struct.unpack_from('<I',exe,60)[0];section=pe+24+struct.unpack_from('<H',exe,pe+20)[0]
base=struct.unpack_from('<I',exe,pe+52)[0]
def code(va,size):
    rva=va-base
    for i in range(struct.unpack_from('<H',exe,pe+6)[0]):
        at=section+i*40;start=struct.unpack_from('<I',exe,at+12)[0]
        if start<=rva<start+max(struct.unpack_from('<I',exe,at+8)[0],struct.unpack_from('<I',exe,at+16)[0]):
            offset=struct.unpack_from('<I',exe,at+20)[0]+rva-start
            return {'address':f'0x{va:08x}','bytes':exe[offset:offset+size].hex()}
    raise ValueError('Unmapped native source instruction')
observed={'formatVersion':1,'sourceSha256':native['sourceSha256'],'platform':platform.platform(),
    'method':'Original LoadImageA(0x2010) -> StretchBlt(SRCCOPY) into 8-bit DIB with construction-time primary palette; later FLC palette updates are separate.',
    'evidence':['0x004589c0','0x0045cf40','0x0045d150','0x00456d30','0x00456dd0'],
    'sourceInstructions':[code(va,size)for va,size in [(0x456d30,149),(0x456dd0,90),(0x458b20,45),(0x42c9c0,143),(0x43b640,73),(0x43d260,109),(0x43f189,56)]],
    'contexts':contexts,'furnitureGrowthDigitMaps':furniture_growth_digit_maps}
destination=ROOT/'tests/fixtures/original-native-ui-gdi.json'
if '--check'in sys.argv:
    if json.loads(destination.read_text(encoding='utf8'))!=observed:raise SystemExit('Native UI GDI observations differ from this Windows baseline')
else:destination.write_text(json.dumps(observed,ensure_ascii=False,indent=2)+'\n',encoding='utf8')
print(json.dumps({'contexts':len(contexts),'images':sum(len(v['images'])for v in contexts.values()),'nonIdentityImages':sum(any(a!=b for a,b in row['indexMap'])for v in contexts.values()for row in v['images'].values())}))

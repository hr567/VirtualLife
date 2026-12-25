"""Build only the HD-2D environments. Coordinates below are stage pixels at ground level."""
import json
import sys
from math import pi, sin, cos, tau
from pathlib import Path
from random import Random

import bpy
from mathutils import Euler, Vector
from mathutils.bvhtree import BVHTree
sys.path.insert(0,str(Path(__file__).resolve().parent))
sys.path.insert(0, str(Path.cwd() / 'frontend/client/artwork/tools'))
import mesh, maps, districts, board, stages, arenas
from mesh import Mesh, tint

OUT=Path.cwd()/'graphics-2dhd/assets/stages'
OUT.mkdir(exist_ok=True)
themes=json.loads(Path('graphics-2dhd/assets/themes.json').read_text(encoding='utf8'))
selection=sys.argv[sys.argv.index('--')+1:] if '--' in sys.argv else []
ink,iron,brass,ivory,wood,brick,slate='242432','394255','ca995b','efdfb6','825037','a54c37','47556a'
glass,light,rose,green='497997','ffe6a0','be5149','467758'

# Crisp corners and planar normals, no rounded plastic bevels.
def cut(self,pos,size,color,bevel=0,rot=(0,0,0)):
    x,y,z=(k*.5 for k in size)
    r=Euler(rot).to_matrix()
    o=Vector(pos)
    self.loft([[o+r@Vector((a,b,h)) for a,b in [(-x,-y),(x,-y),(x,y),(-x,y)]]
                for h in (-z,z)],color,False)

Mesh.box=cut

def house(c,high=False):
    m=Mesh()
    top=104 if high else 73
    m.surface='plaster'
    m.box((0,0,top/2),(91,68,top),c)
    for z in range(0,top,33):
        m.box((0,0,z+1),(95,72,3),ivory)
        for j in range(4):
            x=21*j-31.5
            m.surface='timber'
            m.box((x,-35,z+17),(15,3,24),wood)
            m.surface='glass'
            m.box((x,-37,z+17),(12,1,20),light if (z+j)%3==0 else glass)
            m.surface='metal'
            for w,h in [(1,23),(14,1)]:
                m.box((x,-38,z+18),(w,1,h),iron)
            m.box((x,-38,z+6),(17,6,2),ivory)
            for d in [-1,1]:
                m.box((d*46,x*.74,z+16),(1,10,18),slate)
        if high and z>55: break
    m.surface='timber'
    for d in [-1,1]:
        m.box((44*d,-35,top/2),(4,4,top),wood)
    if high:
        m.box((0,0,top),(99,76,6),iron)
        m.box((-24,9,top+8),(22,26,16),slate)
        m.rod((22,6,top),(22,6,top+30),1,iron)
    else:
        for d in [-1,1]:
            m.box((0,d*21,88),(107,53,5),brick,.1,(d*-.59,0,0))
            for i in range(-49,51,10):
                m.box((i,d*21,91),(1.5,52,2),tint(brick,.72),0,(d*-.59,0,0))
        m.box((0,0,104),(108,6,5),wood)
        m.box((26,7,104),(9,9,23),brick)
    for i in range(-5,6):
        m.box((i*8,-45,30),(8,21,3),rose if i%2 else ivory,0,(.32,0,0))
    return m

def foliage(c):
    m=Mesh()
    m.surface='timber'
    m.rod((0,0,-8),(2,1,79),7,wood,3,7)
    m.surface='leaf'
    for i in range(7 if mesh.LOW else 12):
        a=i*2.4
        x,y,z=cos(a)*28,sin(a)*28,48+i*3
        m.rod((0,0,24),(x,y,z),2.6,wood,1,5)
        m.rings((x,y,z),[(-12,9,9),(0,22,23),(14,15,15),(22,3,3)],
                tint(c,.61+.046*i),6,smooth=False)
    m.rings((1,1,84),[(-23,34,32),(5,25,29),(24,7,8)],tint(c,1.22),7,smooth=False)
    return m

stock=maps.kit
def kit(kind,c):
    if kind in ('tree','avenue'): return foliage(c)
    if kind in ('hall','office','villa','toy'):return house(c,kind in ('hall','office'))
    if kind=='tile':
        m=Mesh()
        m.surface='plaster'
        board.diamond(m,[(-10,49),(-1,49),(0,48)],'443932')
        board.diamond(m,[(0,48),(.5,47)],brass)
        return m
    return stock(kind,c)

maps.kit=kit
stages.kit=kit
arenas.kit=kit
board.NAVY='312632'
for k,(c,ids) in board.EVENTS.items():
    board.EVENTS[k]=(tint(c,.84),ids)
for key,c in {'park':'71914d','study':'7e935a','desert':'c69753','play':'414868','social':'617e64','acient':'83915b','business':'40475d','lost':'7f8064'}.items():
    districts.PALETTES[key]=(c,'ad926c','867361',green,rose)

def landscape(name):
    maps.scene(name)
    rng=Random(6601)
    data=maps.DATA[name]
    centers=[(o.location.x,-o.location.y*.56) for o in bpy.context.scene.objects if o.data.name=='tile']
    # Reject shore, road and deck triangles using the same meshes we export.
    bpy.context.view_layer.update()
    blockers=[]
    for o in bpy.context.scene.objects:
        if o.data.name.split('.')[0] in ('water','deck','paving'):
            blockers.append(BVHTree.FromPolygons([o.matrix_world @ v.co for v in o.data.vertices],
                [p.vertices[:] for p in o.data.polygons],epsilon=1.5))
    # Clumps are placed off the path, clustered by elevation with irregular edges.
    for i in range(16):
        m=Mesh()
        m.surface='leaf'
        for _ in range(20 if mesh.LOW else 55):
            x=(i%4+rng.random())*data['dimensions']['width']/4
            y=(i//4+rng.random())*data['dimensions']['height']/4
            if any(abs(x-u)+abs(y-v)*1.65<101 for u,v in centers):continue
            if any(t.ray_cast((x+7,-y/.56+5,100),(0,0,-1))[0] is not None for t in blockers):continue
            if name in ('play','business','social'):
                m.box((x,-y/.56,-15),(19,19,2),slate)
                continue
            sand=name=='desert'
            for j in range(3):
                p=(x+7*j,-y/.56+5*j,-16)
                c=rng.choice(['cb934b','ad7538','d3a662'] if sand else ['7a9947','809e4b','567137'])
                m.rings(p,[(0,8,6),(rng.randint(7,16),1,1)],c,5,smooth=False)
                if j==1 and not sand:
                    m.box((p[0],p[1],-1),(5,6,5),rng.choice([ivory,rose,light]))
        if m.points: m.object('underbrush')

def scene(place):
    m=Mesh()
    def box(x,y,z,w,d,h,c,surface='timber',rot=0):
        m.surface=surface
        m.box((x,-y/.56,z),(w,d,h),c,0,(0,0,rot))
    def ball(x,y,z,w,h,c):
        m.oval((x,-y/.56,z),(w,w,h),c,n=8)
    def put(obj,x,y,w,h,label):
        o=obj.object(label)
        o.location=(x,-y/.56,0)
        o.scale=(w/100,w/100,h/100)
        return o
    def wheel(x,y,r,c):
        for i in range(32):
            a=i*tau/32
            def p(t):return (x+r*cos(t),-y/.56,1.17*r+r*sin(t))
            m.rod(p(a),p(a+tau/32),3,c,n=6)
            if i%2==0:
                m.rod((x,-y/.56,1.17*r),p(a),1.4,brass,n=5)
                m.box(p(a),(15,14,18),[rose,light,glass,brass][i//2%4])
        for d in [-1,1]:m.rod((x+d*55,-y/.56,0),(x,-y/.56,r*1.17),6,iron)
    def desk(x,y,w):
        box(x,y,53,w,45,7,wood)
        for i in (-1,1):box(x+i*(w/2-8),y,26,9,34,52,wood)
        box(x,y,45,w,40,5,brass)
    def screen(x,y,z,w):
        box(x,y,z,w,14,w*.68,ink)
        box(x,y+4,z,w-7,2,w*.68-8,glass,'glass')
        for i in range(3):box(x-5,y+5,z+7-6*i,w*.5-i*2,1,1.5,light,'glass')
    def pine(x,y,h,c):
        box(x,y,h*.3,12,13,h*.6,wood)
        for i in range(3):
            r=h*(.36-i*.06)
            m.surface='leaf'
            m.rings((x,-y/.56,h*(.22+.19*i)),[(0,r,r),(.48*h,.5,.5)],tint(c,.65+.2*i),8,smooth=False)
    def car(x,y,c):
        box(x,y,35,140,60,43,c,'metal')
        box(x,y,69,82,54,30,glass,'glass')
        box(x,y,87,90,62,5,c)
        for i in [-1,1]:
            ball(x+i*44,y+16,17,17,17,ink)
            ball(x+i*44,y+23,17,8,8,brass)
            box(x+i*60,y+17,44,16,4,8,light,'glass')

    night=place in 'lake stars camp campsite snow midway storm club lane computer attic'.split()
    coast=place in 'beach sunset port lake autumn river midway'.split()
    wild=coast or place in 'ski dunes peak stars storm crater camp campsite zoo track fair snow'.split()
    city=place in 'lane hotel house civic station hospital chapel campus castle rail airport'.split()
    floor=Mesh()
    floor.surface='plaster' if city or wild else 'timber'
    base=('eadfda' if place in ('ski','snow','peak') else 'cc915d' if place in ('beach','dunes','crater')
          else '495066' if night else '78905b') if wild else '73685e' if city else '95694d'
    vista=place in ('lake','stars','storm','sunset','beach','dunes','peak','river','autumn','crater')
    if vista:floor.box((320,-924,-12),(1900,1150,22),base)
    else:floor.box((320,-370,-12),(1900,2400,22),base)
    floor.object('ground-'+place if wild else 'paving')
    if wild or city:
        # Backdrop, mountain ridges and moon sit at different depths.
        sky=Mesh()
        sky.box((320,320,270),(2600,10,1350),glass)
        sky.object('sky')
        if not vista:box(320,65,-130,2000,1000,230,base)
        if wild:
            for i in range(-3,12):
                h=85+(i*79)%140
                if place in ('ski','peak','crater'):h*=1.65
                c='a87551' if place in ('dunes','crater') else '465576' if night else '758792'
                if vista:
                    h*=.41 if place!='peak' else .55
                    if 3<=i<=5:h*=.54
                ridge=-335 if vista else -172
                m.rings((i*94,ridge,0),[(0,160,96),(h*.86,36,29),(h,3,4)],c,7,smooth=False)
                if place in ('peak','ski','snow','campsite'):
                    m.rings((i*94,ridge,h*.73),[(0,60,47),(h*.3,1,2)],'fff6e1',7,smooth=False)
            if vista:
                m.surface='glass'
                ball(413,148,34,24,24,'ffeda9' if night else 'ffbd76')
                if place in ('lake','autumn','river'):
                    for j in range(42):
                        px=j*23-160
                        pine(px,193+7*sin(j),18+21*abs(sin(j*2.6)),'1d3452' if night else '384c48')
        if coast:
            water=Mesh()
            water.box((320,-456 if vista else -373,1),(1700,220 if vista else 386,4),'397991' if not night else '284667')
            water.object('water')
            if place in ('port','beach','sunset'):
                for k in range(11):box(510,241+k*10,8,115,16,5,wood)
                m.rings((285,-350,10),[(0,69,17),(30,99,22)],'f1d89b',10,smooth=False)
                box(294,193,61,83,29,41,glass,'glass')
                box(317,191,100,4,5,100,ivory)
                box(336,191,133,36,6,20,rose)
        if city or place=='snow':
            for i in range(-1,6):
                put(house([brick,'af8b6e','8b7359'][i%3],place in ('lane','hotel','hospital','civic','campus','airport')),i*185-40,198,184,170+i%3*28,'facade')
            if place in ('civic','campus','hotel','castle','chapel'):
                for x in (204,244,396,436):
                    box(x,243,87,19,19,175,ivory,'plaster')
                    box(x,243,174,31,27,10,brass)
                box(320,243,188,288,40,25,ivory)
                if place in ('chapel','castle'):
                    for x in (210,430):pine(x,213,305,slate)
                    box(320,258,220,9,9,83,brass)
                    box(320,258,230,44,9,9,brass)
            if place in ('hospital','station','lane','hotel'):
                car(444,275,ivory if place!='lane' else rose)
                if place in ('hospital','station'):
                    box(444,275,95,33,22,12,rose,'glass')
                    for w,h in ((7,27),(27,7)): box(444,294,37,w,2,h,rose)
            if place in ('rail','airport'):
                box(290,202,70,540,76,84,ivory)
                for x in range(60,540,42):box(x,225,83,26,5,25,glass,'glass')
                box(290,226,52,540,4,8,rose)
                if place=='airport':box(285,235,56,52,330,9,ivory,'metal',.46)
                else:
                    for y in (280,300):box(320,y,3,1200,6,8,iron)
        if place in ('fair','midway'):wheel(355,264,148,rose)
        if place in ('camp','campsite'):
            put(stock('tent','b97846'),418,293,213,162,'canvas')
            for i in range(16):ball(256+22*cos(i),314+11*sin(i),6,7,6,slate)
            for i in range(5):ball(254+8*cos(i*4),314,20,9,14+6*i,light if i%2 else 'ff7738')
        if place=='snow':
            for z,r in [(40,46),(106,31)]:ball(424,306,z,r,r,ivory)
            for x in (412,436):ball(x,321,112,4,4,ink)
            box(424,306,77,75,63,11,rose)
            box(424,306,139,65,57,21,rose)
        if place=='ski':
            m.rod((24,-405,142),(655,-404,326),2,ink)
            for x in (130,340,550):
                box(x,226,91+x*.29,63,37,69,rose)
                box(x,239,105+x*.29,51,5,34,glass)
        if place=='track':
            box(320,320,2,1300,322,4,brick)
            for i in range(5):box(320,244+i*38,5,1300,3,2,ivory)
        if place=='zoo':
            for x in (232,336,446):
                ball(x,235,53,23,18,wood)
                ball(x+21,235,79,12,12,wood)
                for d in (-1,1):box(x+d*16,235,22,5,6,44,wood)
            for x in range(0,700,55):box(x,278,30,10,10,60,wood)
            box(320,278,41,900,8,12,wood)
        for i,x in enumerate([15,88,570,629,-60,717]):
            if place in ('beach','desert','dunes','sunset'):
                put(stock('palm','479668'),x,309,156,194,'palms')
            elif wild and place not in ('autumn','fair','crater','track'):
                pine(x,278+i%2*55,186+i%3*55,'294854' if night else '31564c')
            elif place!='crater':
                put(foliage('c46127' if place=='autumn' else green),x,333,148,168,'trees')
    else:
        theater=place in ('concert','theater','runway','club','dance','hall')
        wall='733340' if theater else '537681' if place in ('clinic','lab','classroom','kitchen') else '875b46'
        box(320,154,195,1530,16,460,wall,'plaster')
        for x in range(-145,920,64):
            box(x,162,156,7,13,328,wood)
            box(x,164,46,59,10,85,tint(wall,.65))
        for z in (12,92,254,278):box(320,167,z,1350,17,8,brass)
        for x in (81,549):
            box(x,170,170,115,10,154,glass if night else 'e8ba85','glass')
            for i in (-1,0,1):
                box(x+i*53,174,170,5,5,161,wood)
                box(x,174,170+i*75,115,5,5,wood)
            box(x,177,97,131,25,9,ivory)
        if place in ('library','study','store','attic','admin','notes','news','lab','kitchen','preschool'):
            for x in (123,478):
                box(x,215,127,168,43,254,wood)
                for j in range(5):
                    for i in range(13):
                        h=23+(i*17+j*29)%20
                        box(x-72+i*12,228,12+j*47+h/2,10,13,h,
                            [slate,brick,green,brass,ivory,iron][(i*7+j*3)%6])
                    box(x,230,8+j*47,168,20,7,'593525')
        if place in ('classroom','preschool','boardroom','court','hall','charity','courtroom','bank','atelier','dance'):
            c={'classroom':'2b554a','court':'fff5d1','charity':rose,'dance':glass,'atelier':'73a398'}.get(place,wood)
            box(320,178,165,302,17,135,brass)
            box(320,185,165,292,6,125,c)
            if place=='court':
                m.rings((320,-355,132),[(0,33,30),(5,33,30)],rose,20)
                for x in (72,568):box(x,340,1,6,850,2,ivory)
            elif place=='classroom':
                for i in range(5):box(263,189,202-i*16,93-i*9,1,2,ivory)
            elif place=='charity':
                for x in (304,336): ball(x,201,166,26,27,rose)
                box(320,250,37,95,64,74,rose)
            elif place=='boardroom':
                for i in range(7):box(240+i*24,190,131+i*5,13,3,29+i*10,light)
        if place in ('bedroom','clinic','home'):
            box(348,275,26,265,111,52,wood)
            box(348,272,58,265,113,14,ivory)
            box(282,272,70,140,111,12,glass)
            box(440,271,77,55,82,18,'fff1cd')
            if place=='clinic':
                for w,h in ((15,72),(72,15)):box(332,171,175,w,4,h,rose)
                box(173,268,91,4,4,182,iron)
                box(183,268,152,21,15,39,'c4e9ee','glass')
        elif place=='vault':
            for r,y,c in [(125,190,iron),(110,199,slate),(97,201,iron),(38,210,brass)]:
                m.rod((320,-y/.56,144),(320,-(y+7)/.56,144),r,c,n=24)
            for j in range(8):ball(320+87*cos(j*pi/4),211,144+87*sin(j*pi/4),6,6,brass)
        elif place=='prison':
            for i in range(13):box(32+i*46,223,150,9,12,300,iron)
            for z in (38,210):box(320,223,z,720,11,10,iron)
        elif place in ('arcade','cubicles','computer','office','news','admin','film'):
            for x in (127,327,517):
                desk(x,272,160)
                screen(x,272,103,103)
                box(x,289,65,62,12,4,ivory)
                if place=='arcade':
                    box(x,249,85,127,56,170,iron)
                    box(x,270,157,122,21,16,rose,'glass')
        elif theater:
            for x in range(0,800,48):
                box(x,196,168,43,33,330,brick if x%96 else '812538','cloth')
                ball(x,245,251,9,9,light)
            for j in range(3):box(320,247+j*18,12-j*5,800,32,23-j*10,wood)
            if place=='concert':
                for i in range(18):box(151+i*20,221,104,11,20,136+93*abs(sin(i*.38)),brass,'metal')
                box(349,276,73,183,68,66,ink)
                for i in range(33):box(266+5*i,296,66,4,20,4,ivory)
        elif place not in ('court','dance'):
            desk(318,275,323 if place=='boardroom' else 205)
            if place in ('birthday','supper','cafe','kitchen'):
                for x in (256,383):ball(x,278,58,29,5,ivory)
                if place=='birthday':
                    for z,r in ((71,43),(96,32)): m.rod((320,-483,z-13),(320,-483,z+13),r,ivory)
                    for x in (303,319,336):
                        box(x,274,121,4,4,28,rose)
                        ball(x,274,136,4,7,light)
                if place=='supper':
                    box(320,180,89,177,50,178,brick)
                    box(320,195,64,129,32,122,ink)
                    for i in range(7):ball(275+i*15,207,25,14,19+16*sin(i*4),light)
            elif place=='lab':
                for i,c in enumerate([rose,glass,green]):
                    ball(273+i*45,275,74,18,22,c)
                    box(273+i*45,275,99,10,10,23,c,'glass')
            elif place=='attic':
                box(320,277,87,118,64,62,wood)
                box(320,277,116,125,69,10,brass)
                box(320,297,100,14,7,22,light,'glass')
            else:
                box(325,273,59,76,32,4,ivory)
                box(259,268,78,9,7,49,ink,'metal',.2)
        for x in (24,597):
            desk(x,365,121)
            box(x,365,96,5,7,79,brass)
            m.rings((x,-650,142),[(-24,36,36),(16,17,17)],light,9,smooth=False)
    m.object('architecture')
    for x in (-17,661):
        put(foliage('244541' if wild else '365944'),x,533,209,221,'foreground')

def build(name,make):
    if selection and name not in selection:return
    for mesh.LOW in (False,True):
        mesh.reset()
        make(name)
        dest=OUT/(name+('.mobile' if mesh.LOW else '')+'.glb')
        assert 0<len(bpy.context.scene.objects)<=1024, name
        result=bpy.ops.export_scene.gltf(filepath=str(dest),export_format='GLB',
                    export_skins=False,export_animations=False,export_texcoords=True,
                    export_vertex_color='ACTIVE',export_materials='EXPORT',export_yup=True)
        assert 'FINISHED' in result
        if not mesh.LOW:
            mesh.finish_project()
            bpy.ops.wm.save_as_mainfile(filepath=str(OUT/(name+'.blend')),compress=True)
    print('Built',name,flush=True)

for name in ('park','play',*[k for k in maps.DATA if k not in ('park','play')]):build(name,landscape)
for i in range(9):build('battle-'+str(i),arenas.scene)
for name in ('studio','final','wardrobe','mixer','choice','reels',*('arcade-'+k for k in ('gas','hammer','fist','firebee','fire','tracking'))):build(name,stages.scene)
for name in themes['locations']:build('set-'+name,lambda key:scene(key[4:]))

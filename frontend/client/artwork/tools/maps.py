"""Coordinates are measured on the 1:4 plans. Repeated kit pieces share one mesh."""
import json
from math import sin, cos, pi, tau, sqrt, asin
from pathlib import Path
import bpy
from details import details, park_house
import mesh
import board, districts
from mesh import Mesh, IVORY, GOLD, INK, tint

TILT = .56
DATA = {m['id']:m for m in json.loads(Path('framework/data/catalog/maps.json').read_text())['maps']}
STONE='ebe2cc'
BLUE='579dcc'
METAL='896747'
GLASS='71bcda'

# base centres, footprint widths and cornice heights, in plan pixels
LANDMARKS = {
 'park':[
    ('cart',336,247,31,24,'e06142'),('pool',231,181,67,3,'519ee1'),('kiosk',122,251,34,32,'48bfd3'),
    ('arch',374,197,35,39,'ffdf62'),('arch',398,211,26,29,'ffdf62'),('arch',419,222,17,22,'ffdf62'),
    ('clock',115,329,24,43,'eb5944'),('clock',248,316,30,45,'ec6531'),
    ('balloon',146,80,21,31,'efc134'),('van',402,153,38,22,'faf5dc'),
    ('slide',174,299,41,21,'5fad70'),('slide',211,283,39,20,'5fad70')],
 'play':[
    ('wheel',378,341,94,99,'c93990'),('tent',512,134,63,47,'543058'),
    ('hall',335,163,62,48,'373270'),('hall',80,173,47,15,'155491'),
    ('hall',533,251,52,19,'46465a'),('hall',384,216,31,22,'845734'),
    ('hall',233,118,35,22,'9b6961'),('hall',431,81,34,18,'418fc8')],
 'business':[
    ('hall',454,190,68,33,'616557'),('hall',200,203,51,19,'12637e'),
    ('office',390,153,33,27,'593f61'),('hall',522,227,48,20,'534b5b'),
    ('office',367,294,33,26,'6b6588'),('pool',311,223,97,3,'36576c'),
    ('office',426,262,41,16,'853d53'),('office',350,90,48,20,'626e80')],
 'lost':[
    ('hall',296,282,70,27,'8f8b65'),('office',138,101,58,32,'616d7c'),
    ('office',288,190,43,23,'8b9096'),('villa',221,230,36,18,'9a7457'),
    ('villa',213,148,39,20,'a1815a'),('villa',245,163,35,23,'844524')],
 'desert':[
    ('villa',199,218,44,19,'e4d4b5'),('pool',214,230,31,1,'2f89d3'),
    ('villa',298,44,46,19,'bc5e40'),('villa',408,272,44,20,'b55239'),
    ('tent',517,123,57,27,'f1e6d1'),('office',351,158,43,16,'5a5e77'),
    ('office',304,352,44,16,'666380'),('obelisk',301,245,11,34,'dfd5b7')],
 'study':[
    ('office',188,255,74,39,'9ab9d7'),('office',254,270,78,42,'53668a'),
    ('office',442,225,96,55,'c9c3c7'),('office',378,237,43,25,'a9abb8'),
    ('kiosk',328,133,49,43,'bd9b57'),('pool',72,293,43,2,'48bdea'),
    ('hall',451,57,60,24,'29465b'),('hall',392,316,60,24,'384651')],
 'social':[
    ('rotunda',315,326,80,58,'eae2d0'),('rotunda',158,96,67,46,'ede9db'),
    ('rotunda',120,199,53,36,'58a7be'),('rotunda',258,201,51,38,'54a3cd'),
    ('pool',405,272,65,6,'4abce2'),('chapel',495,413,68,43,'ffedc0'),
    ('hall',575,82,73,38,'686041'),('office',363,466,76,34,'588797'),
    ('office',337,168,68,46,'a76d49'),('office',440,153,54,30,'84b5d5')],
 'acient':[
    ('ruin',518,229,39,26,'dfcea5'),('ruin',316,359,48,34,'b27c3c'),
    ('obelisk',343,413,15,29,'c6b284'),('obelisk',487,182,10,16,'e8d6b3'),
    ('obelisk',578,219,12,14,'dfcca6'),('bridge',120,450,49,8,'785037')]
}
# Manually traced satellites and lamps, including their original roof colours.
SETS={
 'park':[
    ('toy',27,13,'75d2cf',[(10,45),(105,40),(46,70),(48,121),(319,321),(385,27),(466,159),(403,326)]),
    ('toy',31,16,'feda56',[(57,24),(26,178),(17,340),(292,354),(442,13)]),
    ('lamp',6,17,'fff1b0',[(103,77),(155,34),(165,142),(250,112),(303,84),(349,110),(343,218),(385,270),(176,329),(164,263),(92,233),(291,314),(350,354),(436,304),(461,81)])],
 'desert':[
    ('villa',30,23,'ac9e80',[(117,186),(382,85),(475,210),(468,302),(345,316),(302,121),(591,215)]),
    ('palm',19,29,'6c9946',[(162,99),(185,89),(402,71),(424,78),(247,201),(356,198),(394,214),(430,250),(393,323),(508,374),(543,276),(566,299),(126,166)])],
 'business':[('tree',15,21,'285544',[(158,94),(204,75),(267,66),(323,64),(189,140),(265,184),(345,229),(221,234),(181,267),(278,337),(416,324),(482,302),(515,180),(443,96)])],
 'study':[('office',47,36,'a4abae',[(91,420),(129,432),(535,298),(555,106),(589,124),(479,100),(292,38),(584,269)])],
 'lost':[('villa',38,22,'98532b',[(38,145),(75,165),(77,71),(393,159),(431,181),(401,199),(386,278),(89,311),(26,270),(150,331),(182,312)])],
 'social':[('villa',43,23,'49a4dc',[(64,31),(96,51),(255,28),(285,48),(670,83),(705,108),(750,206),(778,224),(320,538),(351,556),(205,551),(236,572),(43,500),(73,519)])],
 'acient':[('tree',13,16,'70723b',[(201,73),(216,105),(264,93),(276,132),(298,111),(408,116),(471,216),(457,237),(278,257),(362,309),(176,369),(163,407),(409,333),(244,215),(165,234),(538,329),(483,397)])],
 'play':[('kiosk',30,22,'494373',[(139,458),(183,436),(542,25),(497,47),(581,65),(624,40)])]
}


def kit(kind,c):
    if kind=='tile':
        return board.base()
    if kind.startswith('badge-'):
        return board.icon(kind[6:],c)
    if kind in ('garden','avenue','promenade','sedan','rock'):
        return districts.feature(kind,c)
    m=Mesh()
    dark=tint(c,.58)
    m.surface='plaster'
    if kind=='cart':
        m.surface='timber'
        rot=(0,0,.63)
        m.box((0,0,33),(87,48,29),'efa461',.41,rot)
        m.box((0,0,47),(91,51,6),IVORY,.41,rot)
        for i in (-1,0,1):
            x,y=20*i,15*i
            m.box((x,y,60),(26,26,26),['51bbc2',c,'87bd4a'][i+1],.32,rot)
            for a in range(i+2):
                m.rod((x+4*(a-i/2-.5),y,73),(x+4*(a-i/2-.5),y,74),1.7,IVORY)
        for i in (-1,1):
            for j in (-1,1):
                x,y=i*21-j*14,i*15+j*19
                m.rod((x,y,14),(x-j*4,y+j*5,14),14,GOLD,n=20)
                m.rod((x-j*4,y+j*5,14),(x-j*5,y+j*6,14),9,c,n=16)
            m.rod((31-i*9,24+i*12,35),(54-i*9,41+i*12,59),2.3,IVORY)
        m.rod((45,53,59),(63,29,59),2.9,c)
    elif kind=='toy':
        park_house(m,c)
    elif kind in ('villa','office','hall','chapel'):
        rot=(0,0,pi/4)
        def block(x,y,z,w,d,h,color,b=.08):
            m.box(((x-y)*.707,(x+y)*.707,z),(w,d,h),color,b,rot)
        block(0,0,4,76,65,8,dark)
        block(0,0,38,71,60,63,STONE,.17)
        block(0,0,69,75,65,5,IVORY)
        floors=3 if kind=='office' else 1
        for side in (-1,1):
            for i in range(floors):
                z=39 if floors==1 else 19+i*18
                for x in (-24,-12,0,12,24):
                    if x or side==1 or i>0:
                        block(x,side*30,z,9,2,20/floors+5,dark)
                        block(x,side*31,z+1,7,2,18/floors+4,GLASS)
                for y in (-20,-7,7,20):
                    block(side*36,y,z,2,11,20/floors+5,dark)
                    block(side*37,y,z+1,2,9,18/floors+4,GLASS)
                m.surface='metal'
                block(0,side*31,z-10/floors-2,71,3,1.45,c)
                block(side*36,0,z-10/floors-2,3,60,1.45,c)
                if not mesh.LOW:
                    m.surface='glass'
                    for x in (-24,-12,0,12,24):
                        if x or side==1 or i>0:
                            block(x,side*32,z+2,1.22,1.5,18/floors+3,IVORY)
                    for y in (-20,-7,7,20):
                        block(side*38,y,z+2,1.5,1.22,18/floors+3,IVORY)
                m.surface='plaster'
            for y in (-28,28):
                block(side*33,y,39,6,6,60,tint(STONE,.88))
        m.surface='timber'
        for j in range(3):
            block(0,-37+j*2,1.5+j*2,25-3*j,11,3,STONE)
        block(0,-31,21,14,3,32,METAL)
        block(0,-34,39,20,9,4,c)
        m.surface='glass'
        block(0,-33,28,10,1.5,11,GLASS)
        m.surface='metal'
        block(0,-34,21,1,1,30,GOLD)
        block(0,0,64,75,64,2.1,dark)
        if kind=='hall':
            m.rings((0,0,66),[(-40,39,29),(40,39,29)],c,20,(pi/2,0,pi/4))
            for i in (-32,-16,0,16,32):
                m.rings((-i*.707,i*.707,66),[(-1,40,30),(1,40,30)],STONE,20,(pi/2,0,pi/4))
        elif kind=='office':
            block(0,0,75,74,64,10,c,.39)
            block(0,0,81,68,58,3,dark)
            block(15,12,88,28,16,13,c)
            for j in range(5):
                block(5+j*5,12,95,2,14,1.6,dark)
            for x in (-25,-11):
                block(x,-9,85,10,28,4,GLASS)
                for y in range(-22,6,7):
                    block(x,y,87,11,1,1,IVORY)
        else:
            for i in (-1,1):
                m.box((-i*11,i*11,85),(80,42,5),c,.22,(-i*.62,0,pi/4))
                for y in range(5,35,7):
                    block(0,i*y,99-y*.68,79,2,2,tint(c,.86))
            block(0,0,99,82,5,4,dark)
            m.surface='timber'
            block(21,14,97,9,9,26,STONE)
            block(21,14,110,11,11,4,dark)
            if kind=='chapel':
                for x in (-25,25):
                    block(x,-29,63,13,14,121,STONE)
                    block(x,-36,86,5,1,47,dark)
    elif kind in ('kiosk','rotunda','tent','ruin'):
        m.rod((0,0,1),(0,0,9),49,dark,n=24)
        m.rod((0,0,9),(0,0,66),32,c if kind=='ruin' else STONE,n=20)
        for i in range(12):
            a=tau*i/12
            x,y=40*cos(a),40*sin(a)
            h=58 if kind!='ruin' else 10+18*(i%4)
            m.rod((x,y,8),(x,y,8+h),3,IVORY,2.6)
            if kind!='ruin':
                m.box((32*cos(a),32*sin(a),44),(4,10,25),BLUE,.12,(0,0,a))
        if kind!='ruin':
            m.rod((0,0,65),(0,0,71),48,GOLD,n=24)
            m.rings((0,0,71),[(0,50,50),(9,41,41),(27,11,11),(30,2,2)],c,24)
            m.oval((0,0,101),(4,4,5),GOLD)
    elif kind in ('tree','palm','lamp','obelisk'):
        if kind=='lamp':
            details(m,kind,c)
            return m
        m.surface='timber' if kind!='obelisk' else 'plaster'
        m.rod((0,0,0),(0,0,85),10 if kind!='obelisk' else 40,METAL if kind!='obelisk' else c,6 if kind!='obelisk' else 20)
        m.surface='leaf'
        if kind=='palm':
            for j in range(8):
                a=j*tau/8
                m.oval((27*cos(a),27*sin(a),80),(33,10,5),c if j%2 else dark,(0,.35,a))
        elif kind=='obelisk':
            m.box((0,0,10),(72,72,20),dark)
            m.rod((0,0,84),(0,0,102),20,c,1)
        else:
            m.oval((0,0,77),(46,46,23),c)
            if kind=='tree':
                for i in range(5):
                    m.oval((23*cos(i*1.25),23*sin(i*1.25),61),(27,27,23),c if i%2 else dark,n=10)
    elif kind=='pool':
        for i in range(3):
            m.rod((0,0,i*3),(0,0,i*3+3),50-i*3,[METAL,IVORY,c][i],n=32)
        for i in range(8):
            m.oval((28*cos(.8*i),28*sin(.8*i),10),(3,3,1),'9fcf71',n=10)
    elif kind=='van':
        m.box((0,0,43),(64,74,53),c,.33)
        m.box((0,16,68),(64,42,43),IVORY,.28)
        m.box((32,15,68),(2,30,21),BLUE)
        for w,h in [(22,6),(6,26)]:
            m.box((0,-37,53),(w,2,h),'e54e44')
        for i in (-1,1):
            for j in (-1,1):
                m.rod((i*30,j*24,14),(i*37,j*24,14),12,INK,n=16)
    elif kind in ('slide','bridge'):
        for i in range(-5,6):
            m.box((i*9,0,84-i*i*3),(10,41,6),c,.14,(0,.4*i,0))
            for j in (-1,1):
                m.rod((i*9,20*j,0),(i*9,20*j,85-i*i*3),1.6,IVORY)
    elif kind=='balloon':
        m.oval((0,0,64),(48,48,39),c)
        m.rod((0,0,8),(0,0,53),9,BLUE,41)
        m.oval((0,0,10),(15,15,8),GOLD)
    elif kind=='clock':
        m.rod((0,0,0),(0,0,75),3,METAL)
        m.oval((0,0,72),(46,12,29),c)
        m.oval((0,-9,72),(40,6,25),IVORY)
        for x,z in [(0,90),(-26,73)]:
            m.rod((0,-15,72),(x,-15,z),2,INK)
    elif kind in ('arch','wheel'):
        wheel=kind=='wheel'
        count=24
        for i in range(count):
            def rim(j):
                a=tau*j/count
                return (42*cos(a),(37 if wheel else -23)*cos(a),56+51*sin(a))
            m.rod(rim(i),rim(i+1),2.45 if wheel else 6,c,n=8)
            if wheel and not i%2:
                m.rod((0,0,56),rim(i),1.1,GOLD,n=7)
                x,y,z=rim(i)
                m.oval((x,y,z-4),(3,3,4),[BLUE,c,GOLD][i%3],n=10)
        if wheel:
            # Seat both footings inside the pier, clear of the diagonal
            # between the heart at (403.5,342) and the next monster.
            m.surface='metal'
            for i in (-1,1):
                x,y=i*13-4,i*10+9
                m.rod((0,0,56),(x,y,0),2.3,'317997',3.6,n=16)
                m.rod((x,y,-1),(x,y,4),5.1,'204872',4.5,n=16)
                m.rod((x,y,4),(x,y,5),4.4,GOLD,n=16)
            m.oval((0,0,56),(7,7,7),GOLD)
            for i in range(12):
                a=tau*i/12
                m.rod((-4+42*cos(a),4+37*cos(a),56+51*sin(a)),
                      (-4+42*cos(a+pi/6),4+37*cos(a+pi/6),56+51*sin(a+pi/6)),.82,'ff8cdc')
                m.rod(rim(2*i),(42*cos(a),37*cos(a),52+51*sin(a)),.64,'ffc764')
    else:
        raise ValueError(kind)
    details(m,kind,c)
    return m


def scene(name):
    data=DATA[name]
    items={}
    occupied=[]

    def put(kind,x,y,w,h,c,depth=None):
        if kind!='tile' and not kind.startswith('badge-'):
            occupied.append((x,y,w*.55))
        key=(kind,c)
        if key in items:
            obj=items[key].copy()
            bpy.context.collection.objects.link(obj)
        else:
            obj=kit(kind,c).object(kind)
            items[key]=obj
        # Plant roots, posts and foundations are embedded in the surface
        # below them. Correct Y so the original screen anchor is retained.
        base=0 if kind=='tile' or kind.startswith('badge-') else -15 if kind in ('avenue','rock','garden','promenade','sedan','lamp') or w<16 else -2
        obj.location=(x*4,(-y*4-base*.8284926)/TILT,base)
        obj.scale=(w*.04,(depth or w)*.04,h*.04)
    for entry in LANDMARKS[name]:
        put(*entry)
    for kind,w,h,c,coords in SETS[name]:
        for x,y in coords:
            put(kind,x,y,w,h,c)
    w,h=data['chipSize']['width'],data['chipSize']['height']
    centers={}
    for chip in data['chips']:
        i,j=chip['column']+1,chip['row']+1
        x=data['chipOrigin']['x']+w*i//2-i//2
        y=data['chipOrigin']['y']+h*j//2
        centers[i-1,j-1]=(x/4,y/4)
        put('tile',x/4,y/4,w/4,25,'f8eac3',h/(4*TILT))
        put('badge-'+board.ICONS[chip['eventId']],x/4,y/4,w/4,25,board.PALETTES[name],h/(4*TILT))
    districts.district(name,data,put,occupied.copy(),centers)


def reference(name):
    # The camera projects the 3D kit into exactly the same XY grid as the FLC layers.
    a=DATA[name]['dimensions']
    w,h=a['width'],a['height']
    bpy.ops.mesh.primitive_plane_add(size=2,location=(w/2,-h/(2*TILT),-2))
    plane=bpy.context.object
    plane.name='Reference • '+name
    plane.hide_render=True
    plane.hide_set(True)
    plane.scale=(w/2,h/(2*TILT),1)
    mat=bpy.data.materials.new('Original plate')
    mat.use_nodes=True
    tree=mat.node_tree
    sample=tree.nodes.new('ShaderNodeTexImage')
    sample.image=bpy.data.images.load(str(Path.cwd()/'.cache/references'/(name+'.png')))
    sample.image.pack()
    tree.links.new(sample.outputs[0],tree.nodes.get('Principled BSDF').inputs['Base Color'])
    plane.data.materials.append(mat)
    bpy.ops.object.camera_add(location=(w/2,-h/(2*TILT)-6000*sqrt(1-TILT**2),6000*TILT),rotation=(pi/2-asin(TILT),0,0))
    camera=bpy.context.object
    camera.data.type='ORTHO'
    camera.data.ortho_scale=w
    camera.data.clip_end=12000
    bpy.context.scene.camera=camera
    bpy.context.scene.render.resolution_x=w
    bpy.context.scene.render.resolution_y=h

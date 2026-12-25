from tailoring import face, locks, tailor, accessories
from mesh import Mesh, skeleton, tint, INK, IVORY, GOLD
from math import pi, sin, cos, tau

# Swatches follow the walking frames, indexed by directory (not save slot).
COATS = [
    'faf8ea c3e5ee 647869 a65227 456139 695745 8a684c 91bde2 f4f1dc 243666 372ca3 c6252b '
    'b9a286 524942 dfba40 ae7858 29223b 3e302a 748376 71848a 71848a 21357b d28b40 2a2526 373338 eee9d8 e6ce76 48372d e8ddbc',
    'fffbed ae7850 ebb85e 47b5a7 77883c 4176a4 303746 f5f1eb f5abb3 2b2525 c93132 25212a '
    'efe4d3 a64228 215565 b99045 352923 44434c 1e4eb2 342c32 342c32 183e94 5e4330 282331 393436 d55a50 e4b56c e8c894 88776a'
]
HAIR = {'w02':'221b1c','m17':'f67420','w17':'ef571f','w15':'9bdbe9','m11':'f7e253','m15':'ffe898',
        'm22':'34232a','m24':'c89364','m26':'aea18d','w26':'f2d174'}
RED, SKIN = 'df3439','ffddae'


def character(name):
    girl, job = name[0]=='w',int(name[1:])
    coat=COATS[int(girl)].split()[job-1]
    hair=HAIR.get(name,'ffea89' if girl else 'bd9766')
    pants='3c3030' if job not in (1,9,22,25,26) else coat
    shade,shine=tint(hair,.72),tint(hair,1.14)
    m=Mesh()
    child=job==27
    width=12 if child else 9 if girl else 10
    for side in (-1,1):
        m.surface='cloth'
        x=side*5.4
        m.bone='Boot.L' if side==1 else 'Boot.R'
        m.rings((x,0,0),[(5,3.3,3.3),(11,3.85,3.9),(15,3.9,4.1),(18,4,4.2),(26,4.7,4.7)],SKIN if girl else pants)
        m.rings((x,0,0),[(8,3.8,3.8),(9,4,4),(10,3.84,3.84)],tint(pants,1.17))
        m.surface='timber' if job==16 else 'porcelain'
        m.oval((x,-2,4),(4.5,7,3.9),tint(pants,.82))
        m.oval((x,-2,2),(4.7,7.1,1.5),INK)
        m.rod((x,0,5),(x,0,9),3.8,IVORY if child else pants)
        for y in (-4,-1):
            m.rod((x-2.1,y,7.23),(x+2.1,y,7.23),.45,IVORY,n=6)
        m.surface='cloth'
        m.bone='Sleeve.L' if side==1 else 'Sleeve.R'
        m.sweep([(side*10,0,43),(side*11.6,-.6,39),(side*12.5,-1,36),
                 (side*13.7,-1.3,33),(side*15,-2,29)],[4.5,4.45,4.13,3.6,3.1],coat,14)
        m.rod((side*14,-1.8,31.5),(side*14.3,-2,30.8),3.8,GOLD)
        m.oval((side*10,0,42),(4.6,4.6,5.3),coat)
        m.oval((side*15,-2,29),(3.4,3.6,2),IVORY)
        m.rod((side*14,-2,31),(side*15,-2,29.8),3.9,tint(coat,.72))
        m.surface='porcelain'
        m.oval((side*12.8,-5.1,26),(1.85,1.9,2.38),SKIN,n=10)
        m.oval((side*15,-3,25),(3.6,3.7,4.3),SKIN)
    m.bone='Body'
    m.surface='cloth'
    m.rings((0,0,0),[(20,width+2,9),(26,width+1,8),(34,width-1,7),(42,width+1,8),(48,6,5)],coat)
    if girl and job not in (5,6,11,14,17,22,25,28):
        edge = 25 if job in (4,10,16) else 15
        m.rings((0,0,0),[(23-(edge-12)*1.4,edge,edge*.81),(20,15,11),(32,9,8)],coat)
    m.oval((0,0,46),(10,8,3),IVORY)
    m.oval((0,-8,43),(2.5,1.5,3),RED if job==1 else GOLD)
    for z in (27,33,39):
        m.oval((1,-8,z),(1,1,1),GOLD,n=10)
    m.rings((0,0,0),[(28,width+.95,8.4),(31,width+.64,8.1)],tint(coat,.67))
    tailor(m,job,girl,coat,width)
    # Tailored backs, gathered cape, shoulder bag or travel pack.
    if job in (10,22,23) or girl and job in (20,21):
        m.rings((0,11,0),[(8,23,6),(19,20,5),(41,13,3),(46,9,3)],RED if job==22 else tint(coat,.7),rot=(0,0,0))
    if job in (3,16,19):
        m.box((0,10,35),(19,10,20),'8c613a' if job!=19 else '629994',.56)
        m.box((0,15,35),(17,4,9),'c39254' if job!=19 else '92d1c6',.4)
        m.box((0,17,36),(4,1,5),GOLD)
    if job in (9,29):
        m.bone='Sleeve.L'
        m.box((16,-4,15),(6,17,13),'5d3a28',.3)
        m.box((16,-4,22),(3,9,4),GOLD)
    if job==13:
        m.bone='Sleeve.R'
        m.oval((-18,-9,23),(10,2.5,13),'f9dfb0')
        for i,c in enumerate([RED,'4f8b96',GOLD,'9160b4']):
            m.oval((-21+i*2,-11,18+i*4),(2,1,2),c)
    if job==25:
        for z in (22,28,34,40):
            m.rings((0,0,z),[(0,12,9),(2,12,9)],IVORY)
    m.bone='Head'
    face(m,job,girl,SKIN,hair)
    hat=job in (1,5,6,7,16) and not (girl and job==1)
    locks(m,job,girl,hair,shade,shine,hat)
    if job in (15,17,23) and name!='w17':
        for i in range(9):
            a=i*tau/9
            m.rod((12*cos(a),12*sin(a),84),(31*cos(a),31*sin(a),95+6*(i%2)),8,hair,.3)
    m.surface='cloth'
    if hat:
        hat={1:IVORY,5:'41562b',6:'46505b',7:'916342',16:'b79142'}[job]
        m.rings((0,1,0),[(78,26,26),(81,27,27),(87,26,26),(94,23,23),(99,16,16),(102,5,5)],hat,32)
        m.rings((0,1,0),[(80,27.4,27.4),(82,27.5,27.5),(84,27,27)],tint(hat,.81),32)
        m.oval((0,1,102),(2.5,2.5,1.15),tint(hat,.78),n=10)
        if job!=5:
            m.oval((0,-6,81),(31 if job in (7,16) else 25,27,2),hat if job!=6 else INK)
        if job==1:
            for size in [(3,2,12),(12,2,3)]:
                m.box((0,-24.1-(.4 if size[0]==3 else 0),90),size,RED)
        else:
            m.oval((0,-25.6,86),(3,1.4,3),GOLD)
    if job in (2,7,11,24):
        m.surface='metal'
        for side in (-1,1):
            m.sweep([(side*12,-22,66),(side*18,-17,66),(side*22,-5,67)],[.91,.85,.68],INK)
            m.oval((8*side,-22,65),(6.4,2,5),INK if job in (7,11) else '735347')
            if job not in (7,11):
                m.oval((8*side,-23,65),(5,1.4,4),'b8d6e0')
            m.sweep([(8*side-3,-24.1,66),(8*side-1,-24.4,68),(8*side+1,-24.1,68.5)],[.41,.64,.12],'f7faf0')
        m.rod((-3,-22,66),(3,-22,66),1,INK)
    accessories(m,job,girl,coat,hair)
    # Tilt the head slightly toward the fixed camera. A narrower torso and
    # smaller boots follow the long student silhouette in the four walk cycles.
    from mathutils import Matrix, Vector
    head = Matrix.Rotation(-.23,3,'X')
    pivot = Vector((0,0,67))
    for i in m.groups['Head']:
        m.points[i]=pivot + head @ (m.points[i]-pivot)
    for point in m.points:
        point.x*=.91
        point.y*=.91
    return m.object(name,skeleton(name))


def skater(name):
    """The bespectacled runner in the five-object tracking game."""
    m=Mesh()
    m.surface='cloth'
    m.rings((0,0,0),[(27,8,7),(41,6,6),(48,7,6)],'e8ba29')
    m.rod((0,0,28),(0,0,32),8,'653c20')
    m.rod((0,-6,33),(0,-6,49),2,'a42215')
    m.bone='Head'
    m.surface='porcelain'
    m.oval((0,0,67),(18,16,18),SKIN)
    m.rings((0,0,0),[(75,20,18),(88,20,18),(92,12,12)],'9d6038')
    m.surface='cloth'
    m.rings((0,0,0),[(77,20.6,18.6),(81,20.6,18.6)],'674425',24)
    m.oval((0,0,92),(4,4,1.6),RED)
    m.oval((0,-12,76),(16,17,2),'754934')
    m.oval((0,-18,62),(4,5,4),SKIN)
    for side in (-1,1):
        m.bone='Head'
        m.oval((side*7,-15,64),(7,3,6),INK)
        m.oval((side*7,-16,64),(6,3,5),'cbdaf1')
        m.surface='glass'
        m.oval((side*7-1.7,-18.8,66),(1.5,.5,1.95),IVORY,n=10)
        m.surface='metal'
        m.sweep([(side*12,-14,64),(side*17,-10,66),(side*18,0,69)], [1,1,.76],INK)
        m.bone='Sleeve.L' if side==1 else 'Sleeve.R'
        m.rod((side*7,0,44),(side*8,0,30),3,RED)
        m.oval((side*9,-1,28),(3,3,4),SKIN)
        m.bone='Boot.L' if side==1 else 'Boot.R'
        m.rod((side*5,0,26),(side*6,0,13),5,'568c18',4)
        m.oval((side*8,-4,8),(7,13,6),'3383c4')
        m.box((side*8,-4,4),(14,29,3),INK)
        for y in (-14,7):
            m.rod((side*8-5,y,3),(side*8+5,y,3),3,'4678bd')
            m.rod((side*8-6,y,3),(side*8+6,y,3),1.7,GOLD)
        for y in (-10,-7,-4):
            m.rod((side*8-4,y,13),(side*8+4,y,13),.67,IVORY,n=6)
    return m.object(name,skeleton(name))


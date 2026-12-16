"""Moving pieces for the arcade boards."""
from mesh import Mesh, IVORY, GOLD, INK, skeleton
from math import pi, cos, sin, tau


def draw(name):
    m=Mesh()
    if name=='tinder':
        skin='ffc086'
        m.surface='cloth'
        m.oval((0,0,36),(15,13,21),'a55d35')
        m.rings((0,0,18),[(0,20,16),(8,18,15),(12,14,13)],'cd8645')
        for s,side in [(-1,'R'),(1,'L')]:
            m.bone='Boot.'+side
            m.oval((s*10,2,13),(8,20,8),skin)
            m.oval((s*11,16,7),(7,11,6),'7f452f')
            m.bone='Sleeve.'+side
            m.sweep([(s*11,0,46),(s*18,-8,36),(s*15,-17,33),(s*4,-28,34+s*4)],[6,5,4.5,4],skin,12)
            m.oval((s*3,-28,34+s*4),(6,5,5),skin)
        m.bone='Body'
        m.surface='timber'
        m.rod((0,-29,3),(0,-29,54),2.3,'9d603f')
        m.rod((-16,-29,5),(16,-29,5),5,'773d2c')
        m.bone='Head'
        m.surface='porcelain'
        m.oval((0,-5,68),(23,22,23),skin,n=26)
        for s in (-1,1):
            m.oval((s*9,-25,66),(3,2,5),INK)
            m.oval((s*8,-26,68),(1.5,1.5,2),IVORY)
            m.oval((s*21,-7,65),(5,5,6),skin)
        m.surface='hair'
        m.oval((0,-3,80),(25,24,18),'bf3830')
        for i in range(15):
            a=i*tau/15
            m.sweep([(14*cos(a),-3+14*sin(a),80),(22*cos(a),-3+22*sin(a),89),
                     (30*cos(a),-3+30*sin(a),93+6*(i%2))],[8,6,.4],('ea5036','d62f28','f56040')[i%3],12)
    elif name=='cub':
        m.surface='cloth'
        m.oval((0,0,36),(29,20,29),'eca044',n=26)
        m.oval((0,-11,32),(23,15,25),'ffdf8c',n=22)
        for s,side in [(-1,'R'),(1,'L')]:
            m.bone='Boot.'+side
            m.oval((s*16,-9,11),(12,16,9),'965237')
            m.bone='Sleeve.'+side
            m.oval((s*23,-13,38),(9,11,15),'efa043',(0,-s*.36,0))
            m.oval((s*17,-20,30),(9,9,8),'794530')
            m.bone='Head'
            m.oval((s*23,0,86),(12,10,12),'895235')
            m.oval((s*23,-6,86),(8,6,8),'ffbe93')
        m.oval((0,0,65),(33,24,30),'ffc050',n=30)
        m.oval((0,-20,55),(17,9,10),IVORY)
        m.oval((0,-29,60),(4,2,3),INK)
        for s in (-1,1):
            m.oval((s*11,-20,73),(12,9,12),IVORY)
            m.oval((s*8,-28,71),(4,3,5),INK)
            m.oval((s*8-1,-31,73),(1.5,1,1.5),IVORY)
            m.oval((s*20,-20,61),(5,2,2.5),'fe8f70')
            m.sweep([(0,-28,55),(s*4,-29,53),(s*8,-28,54)],[1,1,.45],INK)
    elif name=='comet':
        m.surface='metal'
        m.rings((0,0,0),[(8,15,13),(21,18,17),(51,13,14),(78,8,10),(97,1,1)],IVORY,22)
        m.surface='glass'
        m.oval((0,-12,57),(10,7,22),'3184d2')
        m.oval((-4,-18,64),(2,1,9),'78ecff')
        for s,side in [(-1,'R'),(1,'L')]:
            m.bone='Sleeve.'+side
            m.surface='metal'
            m.sweep([(s*10,0,47),(s*26,0,39),(s*43,0,22),(s*49,0,17)],[12,10,6,2],'6595e9')
            m.oval((s*34,1,26),(6,7,20),IVORY)
            m.oval((s*34,1,38),(6.2,7.2,8),'ff654d')
            m.bone='Boot.'+side
            m.rod((s*9,0,20),(s*9,0,5),7,INK,9)
            m.rod((s*9,0,7),(s*9,0,-11),7,'ffaa47',1)
        m.bone='Head'
        m.oval((0,0,82),(6,7,12),'ef544d')
    else:
        m.surface='timber'
        m.rod((26,0,0),(-11,0,64),6,'c96c3e',5)
        m.rod((25,0,1),(17,0,15),7,'653950')
        m.surface='metal'
        m.bone='Head'
        m.rod((-39,0,49),(17,0,81),21,'f2573c',21,n=30)
        for s in (-1,1):
            m.rod((-11+s*24,0,65+s*14),(-11+s*29,0,65+s*17),23,GOLD,n=28)
            m.rod((-11+s*29,0,65+s*17),(-11+s*32,0,65+s*18),19,'ffb661',n=28)
        m.oval((-11,-20,65),(10,3,10),IVORY)
    return m.object(name,skeleton(name,True))

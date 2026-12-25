"""Miniatures for the HUD, centered on their existing hit rectangles."""
from mesh import Mesh, GOLD, IVORY, INK
from stages import die, NAVY, CORAL, CYAN
from math import pi, cos, sin, tau


def draw(name):
    for slot in range(6):
        m=Mesh()
        m.surface='metal'
        if slot<4:
            for height,extent,c in [(-6,96,NAVY),(-3,94,CYAN),(0,88,'256a9a')]:
                m.box((0,0,height),(extent,extent*.93,6),c,.88)
        if slot==0:
            for i in range(3):
                m.box((i*16-16,-14+i*4,10),(12,21+i*8,9),[CYAN,IVORY,GOLD][i],.49)
            m.box((0,-34,7),(60,5,8),IVORY)
        elif slot==1:
            m.box((0,0,8),(53,62,11),'ed8d45',.85)
            m.box((0,9,14),(54,33,9),GOLD,.85)
            for s in (-1,1):
                m.box((s*13,-4,18),(7,46,4),'944835',.8)
                m.box((s*13,-12,20),(10,11,4),IVORY,.6)
            m.sweep([(-9,29,11),(-6,36,11),(6,36,11),(9,29,11)],[3]*4,'f8d976')
        elif slot==2:
            for i in (-1,0,1):
                m.box((18*i,0,7),(19,60,5),IVORY if i else 'c1e8de',.48,(0,(-1)**i*.21,0))
                m.rod((18*i-8,-16,12),(18*i+8,11,12),2,'46aeb0')
            m.oval((6,3,16),(12,12,12),CORAL)
            m.oval((6,-5,23),(5,5,5),IVORY)
            m.rod((6,3,16),(6,-19,9),10,CORAL,1)
        elif slot==3:
            m.rod((0,0,4),(0,0,13),21,IVORY,n=24)
            for j in range(8):
                a=tau*j/8
                m.box((21*cos(a),21*sin(a),10),(12,10,7),IVORY,.55,(0,0,a))
            m.rod((0,0,12),(0,0,15),12,NAVY,n=24)
            m.rod((0,0,15),(0,0,17),8,GOLD,n=24)
        elif slot==4:
            die(m,0,-40,29,54)
        else:
            m.rod((0,0,-5),(0,0,2),35,GOLD,n=24)
            m.sweep([(-14,8,6),(-10,20,6),(3,24,6),(14,14,6),(12,7,6),(0,-3,6),(0,-9,6)],[5]*7,NAVY)
            m.oval((0,-21,6),(5,5,5),NAVY)
        obj=m.object('control-'+str(slot))
        obj.location=(slot*120,0,0)

"""Details traced on the map plates, in the local axes of each shared kit."""
from math import sin,cos,tau,pi
from mesh import tint, GOLD, IVORY, INK
import mesh


def park_house(m,c):
    # In the park the repeated houses have rounded toy roofs, a solid blue
    # display window and a folding side awning. Other districts have eaves.
    m.surface='plaster'
    r=(0,0,pi/4)
    def box(x,y,z,w,d,h,col,b=.16):
        m.box(((x-y)*.707,(x+y)*.707,z),(w,d,h),col,b,r)
    box(0,0,31,68,57,60,'ffedbc',.34)
    box(0,0,68,76,66,31,c,.83)
    box(0,0,81,66,57,14,tint(c,1.03),.7)
    box(13,7,90,13,16,17,tint(c,.93))
    m.surface='glass'
    for s in (-1,1):
        box(0,s*28,32,43,3,36,'477baa')
        box(-18,s*30,32,3,2,33,'90c9f4')
        box(s*34,0,25,3,26,40,'784b31')
        m.surface='cloth'
        m.box((s*29,s*29,40),(21,30,4),'a5359e',.22,(0,.51*s,pi/4))
    m.surface='metal'
    for x,y in [(-27,-22),(-27,22),(27,-22),(27,22)]:
        box(x,y,3,7,7,14,'b06c4c')


def details(m,kind,c):
    dark=tint(c,.71)
    m.surface='metal'
    if kind=='lamp':
        m.rings((0,0,0),[(0,31,31),(4,31,31),(8,22,22),(13,11,11)],GOLD)
        m.rod((0,0,9),(0,0,70),8,GOLD,5)
        m.rod((0,0,61),(0,0,66),14,'945933')
        m.surface='glass'
        m.oval((0,0,82),(46,46,18),c,n=24)
        m.oval((-19,-24,92),(9,9,5),IVORY,n=10)
    elif kind=='obelisk':
        m.surface='plaster'
        for z,r in [(19,39),(25,34),(78,24)]:
            m.box((0,0,z),(r*2,r*2,3),tint(c,.84),.48,(0,0,pi/4))
    elif kind in ('kiosk','rotunda','tent','ruin'):
        m.surface='plaster'
        for j in range(12):
            a=j*tau/12
            x,y=40*cos(a),40*sin(a)
            h=58 if kind!='ruin' else 10+18*(j%4)
            m.rod((x,y,8),(x,y,14),5,IVORY,3.2,n=8)
            m.rod((x,y,h+4),(x,y,h+8),3.3,IVORY,5,n=8)
            if kind=='ruin':
                if not j%3:
                    m.box((x*1.24,y*1.24,5),(19,9,9),c,.31,(.13,.04,a+.78))
            else:
                m.surface='metal'
                m.sweep([(49*cos(a),49*sin(a),71),(41*cos(a),41*sin(a),80),
                         (10*cos(a),10*sin(a),98)],
                        [1.35,1.28,.65],GOLD if kind!='tent' else 'f29391',6)
                m.surface='glass'
                m.rod((33*cos(a),33*sin(a),32),(33*cos(a),33*sin(a),57),1.55,'bce5ef',n=6)
                m.surface='plaster'
    elif kind in ('tree','palm'):
        m.surface='timber'
        for i in range(5):
            a=tau*i/5
            m.sweep([(0,0,19),(9*cos(a),9*sin(a),38),(22*cos(a),22*sin(a),56)],
                    [4,3,1], '926944')
        if kind=='palm':
            for j in range(6):
                m.rod((0,0,8+10*j),(0,0,10+10*j),11-j*.62,'6a4630',10-j*.62,n=8)
            for s in (-1,1):
                m.oval((s*9,-5,73),(7,7,8),'977347',n=10)
        m.surface='leaf'
        for j in range(8):
            a=tau*j/8
            if kind=='palm':
                m.sweep([(0,0,85),(19*cos(a),19*sin(a),96),(38*cos(a),38*sin(a),87),
                         (57*cos(a),57*sin(a),66)], [2,7,5,.18],tint(c,1.16))
            else:
                m.oval((29*cos(a),29*sin(a),76+7*sin(a*3)),(18,16,17),
                       tint(c,1.03+.05*(j%3)),n=10)
                if not mesh.LOW:
                    m.oval((35*cos(a),35*sin(a),87+7*sin(a*3)),(7,8,5),
                           tint(c,1.21),n=8)
    elif kind=='van':
        for side in (-1,1):
            for j in (-1,1):
                m.rod((side*30,j*24,14),(side*38,j*24,14),9,'5a963f',n=14)
                m.rod((side*38,j*24,14),(side*39,j*24,14),4,INK,n=12)
            m.box((side*29,14,68),(8,32,24),'36768f')
            m.box((side*13,37,59),(24,4,39),'316a91',.48)
            m.box((side*22,-37,30),(9,4,6),GOLD)
        m.box((0,-36,21),(63,7,6),'636066')
        m.box((0,13,91),(23,14,4),INK)
        m.surface='glass'
        m.box((0,13,96),(20,12,9),'ed2525',.65)
    elif kind=='pool':
        m.surface='glass'
        for i in range(3):
            m.oval((12-9*i,-11+12*i,9.35),(9,4,.39),'83d6ed',n=12)
        m.surface='leaf'
        for j in (1,3,6):
            x,y=27*cos(.8*j),27*sin(.8*j)
            for i in range(5):
                a=tau*i/5
                m.oval((x+2*cos(a),y+2*sin(a),11),(2.7,1.35,1.24),IVORY,(0,-.42,a),8)
            m.oval((x,y,12),(1.6,1.6,1.8),GOLD,n=8)
    elif kind in ('slide','bridge'):
        for s in (-1,1):
            path=[(j*9,21*s,99-j*j*3) for j in range(-5,6)]
            m.sweep(path,[1.75]*len(path),IVORY if kind=='slide' else dark)
            for x,y,z in path:
                m.rod((x,y,z-16),(x,y,z),1.24,GOLD if kind=='slide' else c,n=6)
    elif kind=='clock':
        m.oval((0,9,72),(40,6,25),IVORY)
        for s in (-1,1):
            for j in range(12):
                a=tau*j/12
                m.rod((31*cos(a),s*13,72+18*sin(a)),(35*cos(a),s*13,72+21*sin(a)),
                      1.66 if j%3==0 else 1.13,INK,n=6)
            m.oval((0,s*15.5,72),(3.8,2,3.8),GOLD,n=10)
        for x,z in [(0,90),(26,73)]:
            m.rod((0,15,72),(x,15,z),2,INK)
    elif kind=='balloon':
        m.surface='cloth'
        for j in range(8):
            a=tau*j/8
            m.sweep([(r*cos(a),r*sin(a),z) for r,z in [(10,10),(39,41),(48,64),(37,89),(2,103)]],
                    [.5,1,1.3,1,.44],IVORY)
        m.rod((0,0,1),(0,0,12),11,'cf8746',13,n=10)
    elif kind=='wheel':
        for j in range(24):
            a=tau*j/24
            x,y,z=42*cos(a),37*cos(a),56+51*sin(a)
            m.oval((x-2,y+2,z),(1.58,1.58,1.58),['ff80c4','38cdda','f7c844'][j%3],n=8)
            if j%2==0:
                m.surface='glass'
                m.box((x,y,z-5),(7,7,6),'7fdaf1',.58)
                m.surface='metal'
                m.box((x,y,z-7),(7.6,7.6,3.2),['ef597b','50a3e6','fac65c'][(j//2)%3],.65)
                m.box((x,y,z-1.8),(8,8,1.65),IVORY,.6)
                for ix in (-1,1):
                    for iy in (-1,1):
                        m.rod((x+ix*3.2,y+iy*3.2,z-6),(x+ix*3.2,y+iy*3.2,z-2),.38,IVORY,n=6)
        m.rod((-9,9,56),(9,-9,56),5,'78c85b')
    elif kind=='arch':
        for j in (-1,1):
            a=[(42*cos(t)+2*j,-23*cos(t)+4*j,56+51*sin(t))
               for t in [i*tau/24 for i in range(25)]]
            m.sweep(a,[2.1]*25,IVORY,6)
        m.box((0,0,2),(96,32,4),'885bcd',.45,(0,0,-.52))

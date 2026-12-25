"""Sculpted families from the supplied N222 and arcade frame sheets."""
from mesh import Mesh, skeleton, IVORY, GOLD, INK, tint
from math import sin, cos, tau, pi
from spirits import spirit
import mesh

RED='c32438'
VIOLET='554375'
SKIN='ffd1a2'


def side_joint(side,part):
    return part+('.L' if side>0 else '.R')


def eyes(m,x,y,z,r=1,angle=.2,angry=0,iris=INK):
    for s in (-1,1):
        m.oval((s*x,y,z),(6*r,3.8*r,8.3*r),IVORY,(0,angry*s,s*angle))
        m.oval((s*x,y-3*r,z-.55*r),(3.45*r,2*r,5.36*r),iris,(0,angry*s,s*angle),12)
        m.oval((s*x-r,y-4.63*r,z+1.45*r),(1.27*r,.82*r,1.6*r),'ffffff',n=10)
        if angry:
            m.sweep([(s*(x-6*r),y-3*r,z+3*r),(s*x,y-3*r,z+5*r),
                      (s*(x+8*r),y,z+8*r)],[.7*r,2*r,.42*r],INK)


def flames(m,c,base,rad,count):
    for i in range(count):
        a=tau*i/count
        h=22+10*(i%3)
        def p(r,z,t):
            return r*cos(a+t),r*sin(a+t),base+z
        m.sweep([p(rad,0,0),p(rad*1.18,h*.38,.1),p(rad*.88,h*.7,-.14),p(rad*.96,h,.32)],
                [rad*.56,rad*.5,rad*.28,.25],tint(c,.89+.05*(i%4)),10)


def monster(m,n):
    c=['82441d','99d88b','a56468','c69cdd','544455','ffd9f3','f0daba','da263c',
       'f59790','ada9c1','ef833c','edd39c','ec9c34','ffe0d6','88d874'][n-1]
    dark=tint(c,.64)
    m.bone='Head'
    if n==1:
        m.surface='timber'
        m.oval((0,0,51),(36,32,32),c,n=24)
        for s in (-1,1):
            for i in range(3):
                m.sweep([(s*8,-12,68),(s*(6+10*i),-17,80-i*4),(s*(7+15*i),-16,87-i*6)],
                        [9,5,.28],tint(c,1.08))
            m.oval((s*12,-26,55),(14,7,9),dark,(0,-s*.33,0))
            m.bone=side_joint(s,'Boot')
            for i in range(3):
                y=(i-1)*20
                m.sweep([(s*13,y*.6,35),(s*25,y,25),(s*29,y,10),(s*41,y-4,5)],
                        [6,4.8,3.2,.62],c)
            m.bone='Head'
        m.surface='porcelain'
        eyes(m,11,-30,48,.99,.29,.34)
        m.oval((0,-28,36),(8,6,3),dark)
    elif n==2:
        m.surface='glass'
        m.rings((0,0,0),[(7,34,31),(10,47,40),(18,44,38),(27,32,27),
                          (37,28,22),(44,10,9)],c,32)
        m.rod((5,0,42),(17,0,65),2,c,1)
        m.oval((17,0,65),(3,3,3),'daffcb')
        for s in (-1,1):
            m.sweep([(s*6,-26,29),(s*11,-25,34),(s*16,-23,28)],[.62,1.2,.4],dark)
            m.oval((s*22,-25,21),(7,4,3),'c1f2ad')
        m.sweep([(-10,-36,16),(0,-36,20),(10,-36,16)],[.35,1.1,.35],dark)
        for i in range(9):
            a=i*tau/9
            m.oval((36*cos(a),31*sin(a),17+i%3),(4,5,5),tint(c,1.09),n=10)
    elif n==3:
        m.rings((0,0,0),[(17,30,28),(30,35,31),(55,34,30),(74,25,22),(81,9,8)],c,24)
        for j in range(4):
            m.oval((0,1,44+j*9),(36-j*2,31-j,15),tint(c,1-j*.084),n=20)
        for s in (-1,1):
            m.oval((s*11,-26,46),(12,7,10),'cb8789')
            m.oval((s*12,-28,59),(14,8,6),dark,(0,-s*.38,0))
            m.bone=side_joint(s,'Sleeve')
            m.oval((s*30,-10,34),(11,10,11),c)
            m.bone=side_joint(s,'Boot')
            m.oval((s*19,-6,12),(17,22,10),'453898')
            m.bone='Head'
        m.oval((0,-33.2,38),(6,4,4),RED)
    elif n==4:
        m.oval((0,0,65),(23,20,22),c,n=24)
        eyes(m,8,-17,67,.74)
        m.oval((0,-21,58),(6,4,5),'ebc3f1')
        for i in range(8):
            a=tau*i/8
            def p(r,z,t=0):
                return (r*cos(a+t),r*sin(a+t),z)
            high=i in (0,4)
            m.bone=side_joint(1 if cos(a)>.01 else -1,'Sleeve' if high else 'Boot')
            end=p(47 if high else 34,87 if high else 10+(i%2)*10,.16)
            m.sweep([p(9,53),p(22,49,-.3),p(31,70 if high else 32,.38),end],
                    [3.4,2.7,1.84,2.2],tint(c,1.07))
            m.oval(end,(6,6,4),c,n=10)
            m.oval((end[0],end[1],end[2]+3),(4,4,1.6),IVORY,n=8)
        m.bone='Head'
        m.sweep([(0,0,80),(4,0,91),(14,0,97)],[3.2,2,2],c)
        m.oval((14,0,97),(7,7,5),c)
    elif n==5:
        m.oval((0,0,39),(27,25,26),'efe4b9')
        m.oval((0,-17,41),(20,11,17),'342938')
        for s in (-1,1):
            m.oval((s*8,-27,44),(2,2,5),'d7f6cf',n=12)
            m.bone=side_joint(s,'Sleeve')
            m.sweep([(s*14,0,42),(s*27,0,39),(s*46,1,48)],[9,8,.25],c)
            m.bone='Head'
        m.surface='cloth'
        m.oval((0,0,60),(43,38,6),c,n=24)
        m.sweep([(0,0,59),(0,0,72),(-5,0,82),(6,0,94),(14,0,95)],
                [31,23,11,4,.33],c,20)
        m.rings((0,0,0),[(63,30,30),(67,29,29)],dark,24)
    elif n==6:
        m.rings((0,0,0),[(17,20,18),(24,31,30),(42,32,32),(61,26,26),(78,8,8)],c,24)
        m.sweep([(0,0,74),(8,0,83),(21,0,88)],[6,3,1.8],c)
        m.oval((21,0,88),(5,5,5),VIOLET)
        m.oval((0,-29,40),(14,5,9),'bc3487')
        m.sweep([(0,-34,40),(0,-38,31),(0,-40,21),(3,-41,14)],[8,9,9,6],'e77888')
        for s in (-1,1):
            m.rod((s*6,-29,54),(s*18,-21,56),1.3,INK,.46)
            m.bone=side_joint(s,'Sleeve')
            m.sweep([(s*20,0,29),(s*32,-8,25),(s*24,-25,36)],[5,5,4],c)
            m.oval((s*23,-25,36),(6,6,6),IVORY)
            m.bone=side_joint(s,'Boot')
            m.rod((s*10,0,20),(s*10,0,5),3,c,5)
            m.bone='Head'
    elif n==7:
        m.oval((0,0,44),(19,18,22),c)
        eyes(m,7,-16,43,.81,.3,.25)
        for s in (-1,1):
            m.sweep([(s*10,0,56),(s*16,0,70),(s*24,0,96)],[16,10,.23],RED,16)
            m.bone=side_joint(s,'Sleeve')
            m.rod((s*15,0,40),(s*30,-6,33),4,c)
            m.oval((s*31,-6,33),(8,6,6),c)
            m.bone=side_joint(s,'Boot')
            m.oval((s*11,0,19),(6.8,7,16.5),c,(0,s*.39,0))
            m.bone='Head'
        m.sweep([(0,7,30),(12,22,25),(25,19,54),(24,22,86)],[3,2,1.5,.3],c)
    elif n==8:
        m.oval((0,0,33),(26,23,27),'d62328')
        m.oval((0,-8,40),(24,24,14),'e4dbfa')
        eyes(m,9,-29,42,.85,.22,.32)
        flames(m,'ff221d',51,15,9)
        for s in (-1,1):
            m.bone=side_joint(s,'Sleeve')
            m.rod((s*16,0,33),(s*35,0,40+s*10),6,c)
            m.oval((s*35,0,40+s*10),(11,12,11),'d0c2e2')
            for j in range(3):
                m.oval((s*(30+j*4),-9,41+s*10),(3,4,5),IVORY,n=10)
    elif n==9:
        m.rings((0,0,0),[(25,9,8),(41,14,13),(62,20,15),(67,16,13)],c)
        eyes(m,7,-13,49,.81,.33,.29)
        for s in (-1,1):
            m.sweep([(s*9,0,62),(s*19,0,72),(s*35,0,91)],[12,7,.38],c)
            m.oval((s*35,0,91),(5,5,5),'d2db47')
            m.bone=side_joint(s,'Boot')
            m.rod((s*6,0,28),(s*12,-4,11),2.9,c)
            m.oval((s*12,-7,8),(5,10,7),'efec67')
            m.bone=side_joint(s,'Sleeve')
            m.rod((s*13,0,43),(s*8,-16,35),3,'cee754')
            m.bone='Head'
        for i in range(3):
            m.oval((0,-20,34+i*4),(12,4,3),'a5d446',n=12)
    elif n==10:
        m.oval((0,0,48),(33,26,35),c,n=24)
        m.oval((0,-18,56),(19,10,22),'eee9f0')
        for s in (-1,1):
            m.oval((s*6,-28,58),(2,1.2,2.6),INK,n=10)
            m.bone=side_joint(s,'Sleeve')
            m.sweep([(s*20,2,66),(s*30,0,52),(s*40,-6,26),(s*44,-9,8)],
                    [9,10,8,7],tint(c,.88),12)
            m.oval((s*44,-9,8),(7,7,7),c)
            m.bone=side_joint(s,'Boot')
            m.oval((s*13,-2,10),(12,14,8),c)
            m.bone='Head'
    elif n==11:
        m.oval((0,0,60),(21,19,20),SKIN,n=20)
        eyes(m,7,-17,59,.76,iris='44598a')
        m.surface='leaf'
        m.oval((0,5,72),(24,21,19),'5ea94e')
        for s in (-1,1):
            m.sweep([(s*3,-8,82),(s*12,-14,76),(s*17,-14,61)],
                    [7,8,.31],'89b751')
            m.rod((s*16,0,58),(s*32,0,67),5,SKIN,.44)
            m.bone=side_joint(s,'Boot')
            m.oval((s*12,0,8),(5,8,8),IVORY)
            m.bone='Head'
        m.bone='Body'
        m.surface='cloth'
        m.rings((0,0,0),[(12,25,23),(21,24,22),(32,18,16),(46,11,9)],c,24)
        for z in (18,28,38):
            m.oval((0,-30+z*.45,z),(2.5,2.5,2.5),IVORY,n=8)
        m.oval((0,16,31),(19,14,18),IVORY)
    elif n==12:
        m.rings((0,0,0),[(20,22,19),(45,29,24),(69,33,28),(84,24,21),(87,13,14)],c,24)
        for s in (-1,1):
            m.rod((s*9,0,31),(s*15,0,4),13,c,2.8,n=14)
            m.oval((s*12,-25,53),(10,3,3.2),IVORY,(0,-s*.35,0))
            m.bone=side_joint(s,'Sleeve')
            m.rod((s*23,0,49),(s*39,-6,46),4,c)
            m.oval((s*39,-6,46),(8,7,7),c)
            m.bone='Head'
        m.sweep([(-11,-22,31),(0,-24,35),(10,-22,35)],[.38,1.44,.34],dark)
        m.bone='Sleeve.L'
        m.rod((40,-5,39),(40,-5,66),1.66,GOLD)
        m.oval((40,-6,65),(10,3,11),'fede43')
        for dx in (-4,4):
            m.rod((40+dx,-9,68),(40+dx,-9,64),1,INK)
    elif n==13:
        m.oval((0,0,47),(31,26,35),c,n=24)
        m.oval((0,-16,34),(22,14,20),'f9d487')
        m.sweep([(0,0,76),(4,0,89),(2,0,97),(5,0,101)],[4,3.5,3,2.5],'bfc6b9')
        for s in (-1,1):
            m.rod((s*16,0,69),(s*26,0,83),6,dark,.4)
            m.oval((s*10,-24,53),(8,4.5,6),dark,(0,-s*.23,0))
            for j in range(3):
                m.oval((s*23,-14,38+j*11),(4,5,3),dark,n=10)
            m.bone=side_joint(s,'Boot')
            m.oval((s*13,-4,10),(9,15,6),c)
            m.bone='Head'
        m.oval((0,-28,44),(4,4,3),INK)
        m.sweep([(0,-27,41),(0,-31,28),(2,-32,16),(2,-32,13)],[6,5.8,4,.42],RED)
    elif n==14:
        m.oval((0,0,42),(29,26,33),c,n=24)
        eyes(m,10,-23,43,1.18)
        m.oval((0,-27,30),(7,4,6),'ef6d8b')
        m.surface='cloth'
        m.rings((0,0,0),[(55,30,27),(67,31,28),(77,21,20),(81,10,10)],'4f91a3',24)
        m.sweep([(0,0,78),(0,0,84),(-4,0,94)],[12,4,13],'4692a4')
        for j in range(3 if not mesh.LOW else 2):
            for i in range(14):
                a=tau*(i+.5*(j%2))/14
                m.oval(((30-j)*cos(a),(27-j)*sin(a),58+j*6),(2.2,2.2,2.2),'23364b',n=6)
        for s in (-1,1):
            m.bone=side_joint(s,'Boot')
            m.oval((s*14,-6,9),(10,16,6),GOLD)
    elif n==15:
        m.rings((0,0,0),[(14,33,26),(21,30,23),(56,13,13),(66,9,9)],c,24)
        eyes(m,7,-15,42,.99,.22,.36)
        m.surface='metal'
        m.oval((0,0,69),(18,34,18),'b6ada3',n=24)
        m.oval((0,-32,69),(11,10,11),RED)
        m.oval((0,32,69),(8,9,8),'766556')
        for j in range(4):
            a=tau*j/4+.33
            m.rod((0,33,69),(37*cos(a),33,69+35*sin(a)),3,IVORY,7,n=8)
        m.surface='porcelain'
        for s in (-1,1):
            m.bone=side_joint(s,'Sleeve')
            m.sweep([(s*14,0,38),(s*26,0,33),(s*36,-4,50)],[3.7,2.8,3],c)
            for i in range(3):
                end=(s*(30+7*i),-4,61-abs(i-1)*5)
                m.rod((s*36,-4,49),end,1.6,c,1.2)
                m.oval(end,(2,2,2),c,n=8)
            m.bone=side_joint(s,'Boot')
            m.oval((s*16,0,8),(17,19,7),'9d9581')


def arcade(m,name):
    m.bone='Head'
    if name.startswith('mouse'):
        fur={'mouse':'e2994d','mouse-grey':'858998','mouse-pink':'fd91ae'}[name]
        m.oval((0,0,39),(39,26,35),fur,n=24)
        if name=='mouse-grey':
            m.surface='metal'
            m.rings((0,0,0),[(57,37,25),(62,36,24),(72,24,19),(76,11,8)],'637088',24)
            m.rings((0,0,0),[(57,37.5,25.5),(60,38,26)],'b1c8db',24)
            for s in (-1,1):
                m.sweep([(s*6,-26,54),(s*14,-26,57),(s*21,-24,62)],[2,2.2,.8],INK)
            m.surface='porcelain'
        elif name=='mouse-pink':
            m.surface='cloth'
            for s in (-1,1):
                m.oval((24+s*8,-16,72-4*s),(9,5,8),'ff6743',(0,-.55,0))
                m.rod((24,-21,72),(24+s*8,-20,61),3,'f85846',5)
            m.oval((24,-22,72),(5,4,5),GOLD)
            m.surface='porcelain'
        m.oval((0,-20,26),(29,13,16),IVORY)
        m.oval((0,-32,33),(5,3,3),INK)
        eyes(m,13,-24,45,1.02)
        for s in (-1,1):
            m.oval((s*28,0,65),(12,7,15),'93522c')
            m.oval((s*28,-5,65),(9,4,11),'eea79d')
            m.oval((s*21,-24,33),(7,3,4),'f08763')
            for j in range(3):
                m.rod((s*12,-33,30-j*2),(s*39,-34,35-j*7),.62,INK,.17,n=6)
            m.bone=side_joint(s,'Sleeve')
            m.oval((s*22,-32,17),(8,6,6),fur)
            m.bone='Head'
        m.bone='Body'
        m.surface='leaf'
        m.oval((0,-1,7),(57,37,9),'5f8138')
        for i in range(12):
            a=tau*i/12
            m.oval((45*cos(a),31*sin(a),10),(10,6,5),tint('7da249',.91+.09*(i%3)),(0,.36,a),10)
    elif name=='fish':
        m.surface='glass'
        m.oval((0,0,42),(37,22,24),'a2c5d0',n=24)
        for s in (-1,1):
            m.oval((-38,0,42+s*9),(6,6,17),'c9d775',(0,-s*.6,0))
            m.oval((35,-2,42+s*2),(6,6,3),'efa99b')
            m.oval((11,s*15,58),(11,7,10),'578083')
            m.oval((11,s*18,58),(9,6,8),IVORY)
            m.oval((14,s*23,58),(4,2,4),'58868b')
            m.bone=side_joint(s,'Sleeve')
            m.oval((-6,s*19,40),(12,5,6),'d9df8d',(0,-.48,0))
            m.bone='Head'
        m.oval((-11,0,62),(16,5,9),'ff693d')
        m.rod((-36,0,43),(-50,0,56),2.5,'679baf',5)
        for side in (-1,1):
            for i in range(5):
                m.oval((-20+i*7,side*(18+3*sin(i)),40+3*sin(i)),(3,2,3),'90b3c0',n=8)
    elif name=='night':
        m.oval((0,0,66),(21,18,20),'211934')
        m.oval((0,0,34),(13,11,17),'383054')
        flames(m,'191426',76,12,9)
        for s in (-1,1):
            m.oval((s*8,-16,65),(8,4,3.5),'e32245',(0,-s*.25,0))
            m.oval((s*8,-19,65),(6,1.4,1.6),'ffd3be',(0,-s*.25,0),10)
            m.bone=side_joint(s,'Boot')
            m.rod((s*6,0,25),(s*13,0,7),6,VIOLET,4)
            m.oval((s*13,-4,6),(6,9,5),RED)
            m.bone=side_joint(s,'Sleeve')
            for i in range(4):
                m.sweep([(s*13,4,46),(s*33,4,59),(s*(36+i*10),4,26-i*3)],
                        [7,13,1],'bb345e')
                m.sweep([(s*13,-4,46),(s*33,-8,59),(s*(36+i*10),3,26-i*3)],
                        [1.6,1.8,.6],INK)
            for i in range(3):
                m.sweep([(s*18,-6,49),(s*32,-10,58),(s*(39+i*10),-2,30-i*3)],
                        [1.2,2.1,.5],'ff758e',12)
            m.rod((s*10,0,42),(s*25,-12,36),3,VIOLET)
            m.oval((s*25,-12,36),(5,5,4),IVORY)
            m.bone='Head'
    elif name=='ember':
        m.oval((0,0,32),(34,29,30),'fa751b')
        flames(m,'ff8916',38,19,8)
        m.oval((0,-17,29),(24,18,23),'ffc02a')
        m.oval((0,-29,28),(15,9,16),'fff184')
        m.oval((-5,-34,34),(8,6,7),IVORY)


def creature(name):
    if name[0].isdigit():
        return spirit(name[1:],int(name[0]))
    m=Mesh()
    if name.startswith('mos'):
        monster(m,int(name[-2:]))
    else:
        arcade(m,name)
    shoulders={'mos03':(30,-10,34),'mos04':(9,0,53),'mos05':(14,0,42),'mos06':(20,0,29),
               'mos07':(15,0,40),'mos08':(16,0,33),'mos10':(20,2,66),'mos12':(23,0,49),
               'mos15':(14,0,38),'mouse':(22,-26,17),'fish':(0,14,42),'night':(13,0,46)}
    if name.startswith('mouse'):
        shoulders[name]=shoulders['mouse']
    anchors={'Sleeve':shoulders[name]} if name in shoulders else {}
    if name=='mos04':
        anchors['Boot']=(9,0,53)
    return m.object(name,skeleton(name,True,anchors))


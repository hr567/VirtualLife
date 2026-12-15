"""The five Spirit families. Variants are the eight frame-set directories."""
from math import pi, sin, cos, tau
from mesh import Mesh, skeleton, tint, IVORY, INK, GOLD
import mesh


def star(m,p,r,c,theta=0,slope=0):
    x,y,z=p
    rows=[]
    for t in (0,.95):
        row=[]
        for i in range(10):
            a=i*pi/5+pi/2
            size=r*(.43 if i%2 else 1)
            dx=size*cos(a)
            offset=t-slope*size*sin(a)
            row.append((x+dx*cos(theta)+offset*sin(theta),y+dx*sin(theta)-offset*cos(theta),z+size*sin(a)))
        rows.append(row)
    m.loft(rows,c,False)


def spirit(kind,level):
    m=Mesh()
    m.bone='Body'
    glow=tint(GOLD,.88+level*.018)
    if kind=='dl':
        # Varnished drum shell, parchment front, brass studs and four pads.
        c=tint('e47030',.93+.012*level)
        m.surface='timber'
        m.oval((0,0,49),(39,33,36),c,n=24)
        m.surface='metal'
        for side in (-1,1):
            for y,r,col in [(21,29,'73351d'),(25,27,glow),(27,25,INK),(28,23,IVORY)]:
                m.rod((0,side*y,49),(0,side*(y+5),49),r,col,n=24)
            if not mesh.LOW:
                for i in range(12):
                    a=tau*i/12
                    m.oval((25*cos(a),side*31,49+25*sin(a)),(1.4,1.4,1.4),glow,n=6)
            m.bone='Sleeve.L' if side>0 else 'Sleeve.R'
            m.sweep([(side*28,0,54),(side*39,-3,52),(side*43,-10,45)],
                    [8,10,7],c)
            m.oval((side*44,-12,42),(8,9,9),'745454',n=12)
            m.bone='Boot.L' if side>0 else 'Boot.R'
            m.rod((side*11,0,26),(side*16,-4,11),6,IVORY)
            m.oval((side*16,-5,9),(8,11,7),IVORY,n=12)
            m.bone='Body'
        m.surface='porcelain'
        m.sweep([(-15,-34,55),(13,-34,55),(12,-34,47),(10,-34,35),(4,-34,38)],
                [1.6,2.3,2.3,2.2,.65],INK)
        m.sweep([(1,-34,64),(-1,-34,51),(-6,-34,41),(-14,-34,34)],
                [2.4,2.45,2.2,.53],INK)
        m.bone='Head'
        for s in (-1,1):
            m.rod((s*14,0,76),(s*26,0,87),3,glow)
            m.oval((s*24,0,85),(15,14,4),'594648',(0,s*.35,0))
        m.box((0,1,86),(12,13,9),'b81e2e',.43)
    elif kind=='fd':
        navy=tint('203175',.93+level*.024)
        m.surface='cloth'
        m.rings((0,0,0),[(27,19,17),(31,36,32),(38,45,38),(44,44,37),
                          (58,31,27),(62,14,13)],navy,32)
        m.rings((0,0,0),[(36,44,37),(38,45.5,38.6),(39,45,38.4)],glow,32)
        for i in range(10):
            a=i*tau/10
            star(m,(41.9*sin(a),-35.6*cos(a),47),6.65,glow,a,.93)
        m.sweep([(-20,0,37),(-33,4,38),(-43,5,33),(-55,6,23)],
                [11,12,8,.3],glow)
        m.bone='Head'
        m.sweep([(0,0,54),(0,0,68),(5,0,84),(12,0,92),(25,0,88),(40,0,97)],
                [14,12,9,7,4,.3],navy,16)
        for j in range(6):
            for s in (-1,1):
                m.oval((s*4.4+max(0,j-2)*2,-12+j*.9,62+j*5),(1.77,2.2,1.56),glow,n=8)
        for s in (-1,1):
            m.bone='Boot.L' if s>0 else 'Boot.R'
            m.sweep([(s*8,0,29),(s*13,-1,20),(s*23,-3,18)],[2.2,1.8,.26],glow)
    elif kind=='sa':
        sky=tint('96cdfa',.95+.015*level)
        m.surface='cloth'
        m.rings((0,0,0),[(12,31,30),(16,33,32),(28,27,26),(45,18,17),
                          (57,18,15),(61,9,10)],sky,24)
        m.rings((0,0,0),[(11,31,30),(13,33,32),(16,33.5,32.5)],IVORY,24)
        m.rod((0,0,16),(0,0,9),18,glow,10)
        star(m,(0,-17.8,44),5.8,IVORY,0,.35)
        m.bone='Head'
        m.oval((0,0,60),(19,16,16),'4e4276')
        for s in (-1,1):
            m.oval((s*6,-15,60),(2,1.5,4),IVORY,n=10)
        m.rings((0,0,0),[(66,36,35),(68,42,41),(72,41,40),(76,26,25),
                          (85,20,19),(92,10,9),(94,3,3)],sky,32)
        m.rings((0,0,0),[(67,41,40),(70,42.6,41.6),(72,41.5,40.5)],glow,32)
        for s in (-1,1):
            m.bone='Sleeve.L' if s>0 else 'Sleeve.R'
            m.sweep([(s*12,0,51),(s*20,0,49),(s*29,-3,38)],[6,7,8.3],sky,12)
            m.oval((s*30,-3,37),(10,10,8.25),IVORY)
            m.oval((s*34,-5,31),(5,5,6),glow)
            if s>0:
                m.rod((33,-6,10),(37,-6,67),1.9,'975d32')
                m.oval((37,-6,66),(6,6,6),glow)
    elif kind=='xr':
        pink=tint('c44b9f',.91+.014*level)
        m.surface='cloth'
        m.rings((0,0,0),[(21,24,21),(26,22,20),(34,12,10),(48,10,8)],pink,20)
        m.rod((0,0,21),(0,0,24),24,IVORY,23,n=20)
        m.rod((0,0,32),(0,0,35),14,glow,12)
        m.bone='Head'
        m.surface='porcelain'
        m.oval((0,0,59),(22,20,22),'ffcca1',n=24)
        m.surface='hair'
        m.oval((0,4,67),(23,22,20),'3b243e',n=20)
        for s in (-1,1):
            m.bone='Head'
            m.oval((s*19,5,80),(12,12,12),'352037')
            m.oval((s*19,3,76),(13,14,3),'9760cc',(0,s*.33,0))
            m.sweep([(s*11,-5,77),(s*16,-12,73),(s*19,-10,55)],
                    [10,8,.4],'43293f')
            m.oval((s*7,-18.6,57),(3.3,1.9,5),INK,n=12)
            m.oval((s*7-1,-20,59),(1.1,.9,1.4),IVORY,n=8)
            m.bone='Boot.L' if s>0 else 'Boot.R'
            m.oval((s*7,0,16),(4,5,9),IVORY)
            m.oval((s*7,-3,8),(5,8,4),pink)
            m.bone='Sleeve.L' if s>0 else 'Sleeve.R'
            m.rod((s*8,0,43),(s*18,-9,36),5,IVORY,3)
            m.oval((s*18,-10,36),(3,4,4),'ffcca1')
            m.oval((s*17,13,46),(5,3,25),'b8de93',(0,s*.98,0))
            m.oval((s*14,13,38),(4,2.6,19),'f8e9b7',(0,s*1.73,0))
        m.bone='Head'
        m.sweep([(-3,-19.6,52),(0,-19,50.6),(3,-19.6,52)],[.23,.81,.23],'bb5549')
        m.bone='Sleeve.R'
        m.rod((-18,-11,35),(-46,-11,74),1.6,glow)
        star(m,(-46,-11,74),7,glow)
    else:
        honey=tint('f4ce76',.92+.014*level)
        m.oval((0,0,38),(21,19,22),INK)
        m.rings((0,0,0),[(19,12,11),(24,18,17),(31,21,19)],honey,24)
        m.rod((0,0,21),(0,0,12),5,honey,.4)
        for s in (-1,1):
            m.bone='Sleeve.L' if s>0 else 'Sleeve.R'
            m.surface='glass'
            m.oval((s*20,14,50),(11,5,22),'fcf4d4',(0,s*.88,0))
            m.oval((s*17,16,34),(9,4,14),'ddeaf6',(0,s*1.21,0))
            m.surface='porcelain'
            m.rod((s*13,-5,43),(s*23,-14,37),3,honey)
            m.oval((s*24,-15,36),(6,6,6),honey)
        m.bone='Head'
        m.oval((0,0,65),(25,23,23),honey,n=24)
        m.oval((0,-12,62),(23,14,13),INK,n=20)
        for s in (-1,1):
            m.oval((s*8,-25,63),(3,2,4.7),IVORY,n=12)
            m.sweep([(s*5,0,84),(s*8,0,94),(s*16,-2,98),(s*22,-3,97)],
                    [1.5,1.2,1,.7],INK)
            m.oval((s*22,-3,97),(2.2,2.2,2.2),'d54331',n=10)
        m.oval((0,-12,76),(26,17,4),IVORY)
    sleeves={'dl':(28,0,54),'fd':(11,0,43),'sa':(12,0,51),'xr':(8,0,43),'yb':(13,0,43)}
    name=str(level)+kind
    return m.object(name,skeleton(name,True,{'Sleeve':sleeves[kind]}))

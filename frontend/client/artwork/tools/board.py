"""Raised enamel tokens. Event IDs are the IDs stored on the original boards."""
from math import cos, sin, pi, tau
import mesh
from mesh import Mesh, GOLD, IVORY, tint

EVENTS = {
    'monster': ('ff7959', [0,8,20,35,46,57,67,77]),
    'career': ('ffcb55', [1,9,21,36,47,58,68,78]),
    'stats': ('ffda72', [2,10,22,37,48,59,69,79]),
    'shop': ('5dd9c9', [3,11,23,38,49,60,70,80]),
    'start': ('56dcaa', [4,12,27,39]),
    'game': ('b492fd', [5,14,29,40,50,61,71,81]),
    'love': ('ff8dae', [15,30,41,51,62,72,82]),
    'fortune': ('9875ee', [6,16,31,42,52,63,73,83]),
    'mission': ('75bdff', [17,33]),
    'travel': ('65c6ff', [28,43,53,64,74,84]),
    'end': ('ffc176', [44,54,65,75,85]),
    'property': ('fbaa61', [24]), 'change': ('a794ff', [25]),
    'pay': ('f8b857', [26]), 'boutique': ('fe93ee', [32])
}
ICONS={24000+i:k for k,(_,ids) in EVENTS.items() for i in ids}
NAVY='273362'
WHITE='fffdf0'


def diamond(m, levels, color):
    # Round the four corners independently of the shallow edge profile.
    rows=[]
    for h,r in levels:
        ring=[]
        for i in range(4):
            a=i*pi/2
            for k in range(5):
                b=a+(k-2)*pi/8
                ring.append(((r-7)*cos(a)+7*cos(b),(r-7)*sin(a)+7*sin(b),h))
        rows.append(ring)
    m.loft(rows,color)


def base():
    m=Mesh()
    diamond(m,[(-10,44),(-9,48),(-6,49),(-1,49),(0,48)],'43517a')
    diamond(m,[(-5,48),(-4,49.3),(-1,49.3),(0,48),(1,46)],'fff5da')
    return m


def icon(key):
    m=Mesh()
    paint=EVENTS[key][0]
    diamond(m,[(1,45),(1.6,45),(2.5,43)],tint(paint,.77))
    diamond(m,[(2.5,43),(3.3,42),(3.9,40)],paint)
    def line(a,b,r=2,c=NAVY,z=5):
        x,y=a
        u,v=b
        m.rod((x,y,z),(u,v,z),r,c,n=8)
    def dot(x,y,r,c=NAVY,z=5):
        m.rings((x,y,z),[(-1.4,r,r),(.4,r,r),(1.1,.89*r,.89*r)],c,16)
    def slab(x,y,w,d,c=NAVY,z=5):
        m.box((x,y,z),(w,d,2.5),c,.55)
    def star(x,y,size):
        points=[(x+size*(1 if i%2==0 else .48)*cos(pi/2+i*pi/5),
                 y+size*(1 if i%2==0 else .48)*sin(pi/2+i*pi/5)) for i in range(10)]
        m.loft([[(u,v,h) for u,v in points] for h in (6,8)],WHITE,False)
    if key=='monster':
        dot(0,0,15)
        for s in (-1,1):
            m.rod((s*9,8,5),(s*18,16,5),5,NAVY,.7)
            line((s*4,1),(s*10,5),2,WHITE,7)
        line((-4,-7),(4,-7),1.45,WHITE,7)
    elif key=='career':
        dot(-6,5,7)
        slab(-6,-8,19,9)
        star(9,8,10)
    elif key=='stats':
        for i,h in enumerate((10,19,29)):
            slab((i-1)*10,h/2-12,7,h,WHITE if i==2 else NAVY)
    elif key=='shop':
        slab(0,-4,26,20)
        slab(4,-7,7,11,WHITE,6.6)
        for i in range(5):
            c=('ff6745',WHITE)[i%2]
            slab((i-2)*6,10,6,9,c,6)
            dot((i-2)*6,5,3,c,6.2)
    elif key in ('start','end'):
        slab(-10,0,3.5,34)
        dot(-10,17,2.7)
        slab(2,8,23,15,WHITE)
        for i in range(4):
            slab(-6.4+i*5.65,4.4+7.2*(i%2),5.7,7.4,NAVY if key=='end' else '11a07c',6.4)
        if key=='start':
            for s in (-1,1):
                line((1,-7+s*6),(8,-7),2,NAVY)
    elif key=='game':
        for s in (-1,1):
            for i in (-1,1):
                line((5*s,16*i),(5*s,-16*i),1.2)
                line((16*i,5*s),(-16*i,5*s),1.2)
            line((-15,s*8),(-8,s*15),1.5,WHITE)
        for i in (0,11):
            dot(i,i,4.3,WHITE)
            dot(i,i,1.8,paint,6.2)
    elif key=='love':
        for s in (-1,1):
            dot(7*s,6,9,'ca315c',5)
        m.loft([[(-16,4,h),(0,-17,h),(16,4,h)] for h in (4,6.2)],'ca315c',False)
        dot(-8,10,2.8,WHITE,6)
    elif key=='fortune':
        pts=[(-10,7,6),(-9,14,6),(2,16,6),(11,12,6),(10,4,6),(0,0,6),(0,-6,6)]
        m.sweep(pts,[3]*len(pts),WHITE)
        dot(0,-14,3.6,WHITE)
    elif key=='travel':
        dot(0,6,12)
        slab(0,-13,9,6)
        for s in (-1,1):
            line((7*s,-2),(3*s,-11),1.5)
        line((0,11),(0,1),2.5,WHITE,7)
    elif key in ('property','pay'):
        slab(0,-5,21,16)
        slab(0,-9,6,9,WHITE,6.5)
        for s in (-1,1):
            line((s*16,0),(0,14),3)
    elif key=='boutique':
        dot(0,5,11)
        slab(0,-10,10,6)
        star(0,5,8)
    elif key=='mission':
        slab(0,0,30,21)
        for s in (-1,1):
            line((14*s,9),(0,-2),1.5,WHITE,7)
    else:
        for s in (-1,1):
            dot(s*9,6,5)
            slab(s*9,-6,12,10)
    return m

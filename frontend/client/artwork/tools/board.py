"""Raised map emblems, traced in the square plane of the original board cells."""
from math import cos, sin, pi, tau, hypot, acos
import mesh
from mesh import Mesh, tint

# The mesh names are shared by both sets of exported stages.
EVENTS = {
    'monster': [0,8,20,35,46,57,67,77],
    'career': [1,9,21,36,47,58,68,78],
    'stats': [2,10,22,37,48,59,69,79],
    'shop': [3,11,23,38,49,60,70,80],
    'start': [4,12,27,39],
    'game': [5,14,29,40,50,61,71,81],
    'love': [15,30,41,51,62,72,82],
    'fortune': [6,16,31,42,52,63,73,83],
    'mission': [17,33],
    'travel': [28,43,53,64,74,84],
    'end': [44,54,65,75,85],
    'property': [24], 'change': [25], 'pay': [26], 'boutique': [32]
}
ICONS={24000+i:k for k,ids in EVENTS.items() for i in ids}

# Ink, amber, paper, game/fortune, and the START disc. Sampled from the
# decoded map plates. Park has pink squares, and desert uses a sand tint.
PALETTES = {
    'park':     ('393929','ffc629','ffffa5','ff9cde','ad8ca5'),
    'study':    ('393939','ffd631','ffff84','ce9cff','b59494'),
    'social':   ('424239','ffce39','ffff8c','c69cff','9c9ca5'),
    'lost':     ('393939','ffce39','ffff8c','c69cff','a58cad'),
    'play':     ('313942','ffce39','ffff8c','c69cff',None),
    'acient':   ('424239','ffce39','efd684','c69cff',None),
    'business': ('423139','ffce39','ffff8c','c69cff',None),
    'desert':   ('4a4231','f7c642','d6cea5','c69cff',None),
}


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


def arc(x,y,rx,ry,start=0,end=tau):
    steps=max(4,round((16 if mesh.LOW else 28)*abs(end-start)/tau))
    angles=(start+(end-start)*i/steps for i in range(steps+1))
    return [(x+rx*cos(a),y+ry*sin(a)) for a in angles]


def icon(key, palette):
    ink,gold,paper,violet,start=palette
    if key in ('monster','love','property','boutique'):
        paint=gold
    elif key in ('game','fortune','pay','change'):
        paint=violet
    elif key in ('start','end'):
        paint='ffffff'
    else:
        paint=paper

    m=Mesh(cap_gain=1)
    diamond(m,[(1,45),(1.6,45),(2.5,43)],tint(paint,.77))
    diamond(m,[(2.5,43),(3.3,42),(3.9,40)],paint)

    # The enamel face is 60 units across. Coordinates below run from the
    # upper left, with the original START baseline along the top-right edge.
    # Convert to Blender Z-up and rotate the relief clockwise 45 degrees
    # before the map applies its own X and Y scale. Leave the diamond fixed.
    k=cos(pi/4)
    def stamp(points,c=ink,z=6.1):
        path=[((x-y)*k,(60-x-y)*k) for x,y in points]
        # Make the upper cap face upwards, including for mirrored pieces.
        if sum(x*v-y*u for (x,y),(u,v) in zip(path,path[1:]+path[:1]))<0:
            path.reverse()
        m.loft([[(x,y,h) for x,y in path] for h in (3.8,z)],c,False)

    def rect(x,y,w,h,c=ink,z=6.1):
        stamp([(x,y),(x+w,y),(x+w,y+h),(x,y+h)],c,z)

    def oval(x,y,rx,ry,c=ink,z=6.1):
        stamp(arc(x,y,rx,ry)[:-1],c,z)

    def line(a,b,width,c=ink,z=6.1):
        x,y=a
        u,v=b
        r=width/(2*hypot(u-x,v-y))
        dx,dy=(y-v)*r,(u-x)*r
        stamp([(x+dx,y+dy),(u+dx,v+dy),(u-dx,v-dy),(x-dx,y-dy)],c,z)

    def arrow(x,y,direction):
        stamp([(x+direction*u,y+v) for u,v in
               [(-6,-2),(0,-2),(0,-4.5),(6,0),(0,4.5),(0,2),(-6,2)]],paper)

    def person(x,y,s):
        oval(x,y-15*s,7*s,7*s)
        # A single silhouette keeps the thin gaps beside the arms visible.
        half=[(0,-7),(6,-7),(9,-5),(10,-2),(10,9),(7,9),(7,-1),
              (6,-1),(6,20),(1,20),(1,9)]
        body=half+[(-u,v) for u,v in reversed(half[1:])]
        stamp([(x+u*s,y+v*s) for u,v in body])

    if key=='monster':
        # The original side-on, fire-breathing dragon, with three dorsal spines.
        stamp([(18,52),(21,47),(23,41),(21,38),(28,38),(33,36),(39,32),
               (27,21),(31,17),(35,15),(40,15),(46,18),(50,23),(51,29),
               (50,36),(51,44),(54,49),(57,52)])
        for tri in [[(41,14),(47,9),(46,16)],[(50,22),(56,18),(53,25)],
                    [(52,30),(58,29),(52,35)],[(52,40),(57,41),(53,44)]]:
            stamp(tri)
        stamp([(35,18),(40,20),(40,24),(38,26),(38,22)],gold,6.9)
        stamp([(33,33),(26,30),(28,34),(22,31),(19,32),(17,29),(15,33),
               (11,30),(7,32),(8,28),(4,27),(7,24),(3,21),(6,19),(3,16),
               (10,13),(10,8),(14,11),(17,6),(17,12),(24,9),(22,14),
               (27,13),(22,19),(25,24),(20,22),(23,27),(27,27)],paper)
    elif key=='career':
        # Event: a star in the speech bubble to the left of the portrait.
        oval(17,16,13,10)
        stamp([(17,24),(23,23),(26,32)])
        stamp([(17+(8.7 if i%2==0 else 3.9)*sin(i*pi/5),
                16-(7.8 if i%2==0 else 3.6)*cos(i*pi/5)) for i in range(10)],gold,7)
        oval(41,25,10.5,10.5)
        stamp([(28,54),(28,43),(29,40),(32,38),(36,37),(46,37),(50,38),
               (53,41),(54,44),(54,54),(50,54),(50,48),(49,48),(49,54),
               (33,54),(33,48),(32,48),(32,54)])
    elif key=='stats':
        person(30,34,1.05)
        for x,y,to in [(4,17,(21,26)),(41,5,(33,17)),(46,31,(41,35)),(4,43,(18,46))]:
            rect(x,y,10,4.5)
            edge=x if x>30 else x+10
            line((edge,y+2.2),to,1.1)
    elif key=='shop':
        # Block awning, glazed display and the round canopy at the entrance.
        rect(7,12,19,11)
        rect(8,25,21,23)
        rect(11,28,15,15,paper,6.8)
        rect(12.4,29.4,12.2,12.2,ink,7.3)
        for d in (0,3):
            line((14+d,31),(21+d,38),.9,paper,7.8)
        stamp(arc(40,20,13,13,pi,tau))
        for i in range(4):
            rect(28+i*6.8,19.8,3.6,10)
        rect(48.4,29.5,1.6,18.5)
        rect(29,46.4,20,1.6)
    elif key in ('start','end'):
        # Two raised circular segments and the native serif wordmark.
        a=acos(9/21)
        for sign in (-1,1):
            stamp(arc(30,30,21,21,sign*pi/2-a,sign*pi/2+a),start if key=='start' else violet)
        word=key.upper()
        for i,letter in enumerate(word):
            x=30+11*(i-len(word)/2)
            def bar(x1,y1,x2,y2,w=1.25):
                line((x+x1,25+y1),(x+x2,25+y2),w)
            if letter in 'REND':
                bar(1.8,0,1.8,10,2)
                bar(0,.55,4,.55)
                bar(0,9.45,4,9.45)
            if letter=='S':
                stamp([(x+9,25.5),(x+9,28.5),(x+8,28.5),(x+7,26.5),(x+3,26.5),
                       (x+2,28),(x+8,30.5),(x+9.5,32),(x+9,34),(x+7,35),
                       (x+1,35),(x+1,32),(x+2,32),(x+3,33.7),(x+7,33.7),
                       (x+7.5,32.5),(x+1.5,30),(x+.7,28),(x+1.5,26),(x+3.5,25)])
            elif letter=='T':
                bar(.5,.6,10,.6,1.5)
                for u in (1,9.5):
                    bar(u,0,u,3)
                bar(5.2,1,5.2,10,2)
                bar(2.5,9.4,8,9.4)
            elif letter=='A':
                bar(1,10,5.3,0)
                bar(5,0,9.3,10,2)
                bar(2,6.4,7.5,6.4)
                for u in (0,6.4):
                    bar(u,9.4,u+4,9.4)
            elif letter=='R':
                stamp([(x+2,25),(x+7,25),(x+9.5,26.5),(x+9.5,29),
                       (x+7,30.6),(x+2,30.6)])
                rect(x+3,26.3,4.4,3,paint,6.8)
                bar(5.5,5,9,10,2)
                bar(8,9.4,10.5,9.4)
            elif letter=='E':
                for v in (.6,5,9.4):
                    bar(2,v,9 if v!=5 else 7,v)
                for v in (0,7):
                    bar(9,v,9,v+3)
            elif letter=='N':
                bar(2,0,9,10,2)
                bar(9,0,9,10)
                bar(7,.55,11,.55)
            elif letter=='D':
                stamp([(x+2,25),(x+5,25),*arc(x+5,30,5,5,-pi/2,pi/2)[1:],(x+2,35)])
                stamp([(x+3,26.4),*arc(x+5,30,3,3.6,-pi/2,pi/2),(x+3,33.6)],paint,6.8)
    elif key=='game':
        # The three dark corners, three rings and two crosses are asymmetric.
        for a in (21,39):
            rect(a-.8,3,1.6,54)
            rect(3,a-.8,54,1.6)
        for x,y in ((12,12),(12,48),(48,48)):
            rect(x-8.5,y-8.5,17,17)
        for x,y in ((30,12),(48,30),(30,48)):
            oval(x,y,7.6,7.6,gold)
            oval(x,y,5.8,5.8,paint,6.55)
        for x,y in ((48,12),(30,30)):
            for d in (-6.7,6.7):
                line((x-6.7,y+d),(x+6.7,y-d),2.5,paper)
    elif key=='love':
        # Keep a gap even where the projected sides of the two hearts meet.
        for x,y in ((18.5,13),(41.5,32)):
            stamp([*arc(x-7,y+4,7.5,7.6,pi*.82,pi*1.88),
                   (x,y+3),*arc(x+7,y+4,7.5,7.6,pi*1.12,pi*2.18),(x,y+20)])
        for x,y in ((26,5),(40,7),(49,17),(7,38),(16,47),(30,53)):
            stamp([(x-1.3,y+.8),(x+.6,y-2),(x+1.3,y-1),(x-.3,y+2)],paper)
    elif key=='fortune':
        # The palm sits behind the question mark, including its separate dot.
        stamp([(21,56),(21,46),(16,41),(13,33),(11,17),(9,13),(10,11),
               (13,11),(16,14),(19,21),(21,22),(21,4),(22,2),(25,2),
               (26,4),(26,19),(27,19),(28,3),(29,1.7),(32,1.7),(33,4),
               (32,20),(34,20),(42,4),(44,3),(46,4),(46,6),(38,24),
               (40,26),(50,14),(52,14),(53,16),(52,19),(43,32),(39,40),
               (36,46),(36,56)])
        stamp([*arc(30,24,9.4,9,pi,2*pi+.83),(33,34),(32,36),(28,36),
               (28,32),(33.5,26.8),*arc(30,24,5.3,4.9,2*pi+.52,pi)],gold,7.25)
        oval(30,41,3.4,3.4,gold,7.25)
    elif key=='mission':
        # Outbox with a folded flap and an amber arrow.
        rect(6,17,48,36)
        rect(7.6,18.6,44.8,32.8,paper,6.5)
        for x in (7,53):
            line((x,25),(30,36),1.6,ink,7.1)
        oval(30,29,2.5,2.5,ink,7.1)
        stamp([(19,14),(30,3),(41,14),(36,14),(36,23),(24,23),(24,14)],gold,7.2)
    elif key=='travel':
        # Balloon, suspension lines, basket and the left-pointing ticket.
        oval(28,22,17.5,17.5)
        for x in (14,21,35,42):
            line((x,32),(27 if x<28 else 29,48),1.2)
        rect(23,47,10,6)
        stamp([(20,22),(30,12),(30,16),(55,16),(55,28),(30,28),(30,32)],ink,6.55)
        stamp([(22,22),(29,15),(29,17.5),(53.5,17.5),(53.5,26.5),(29,26.5),
               (29,29)],paper,7.2)
        for x in (44,49):
            rect(x,17,1.1,10,ink,7.65)
    elif key=='property':
        rect(9,28,42,23)
        rect(11,31,38,18,gold,6.65)
        rect(17,31,26,18,ink,7)
        rect(44,16,5,9)
        stamp([(5,28),(30,12),(55,28)])
        stamp([(17,15),(30,3),(43,15),(36,15),(36,50),(24,50),(24,15)],paper,7.65)
    elif key=='change':
        for x in (15,45):
            person(x,32,1)
        arrow(30,12,-1)
        arrow(30,47,1)
    elif key=='pay':
        stamp([(4,25),(30,3),(56,25)],paper)
        rect(17,25,26,25,paper)
        for x in (5,55):
            line((x,10),(x+(4 if x<30 else -4),13),2)
        oval(30,19,10,11,ink,6.9)
        stamp([(25,29),(35,29),(36,43),(46,52),(43,55),(34,46),
               (26,46),(17,55),(14,52),(24,43)],ink,6.9)
        for sign in (1,-1):
            stamp([(30+sign*x,y) for x,y in
                   [(4,30),(11,32),(17,36),(24,43),(21,46),(15,40),
                    (10,37),(4,35)]],ink,6.9)
    elif key=='boutique':
        # Research: bulb with a filament, screw cap and short rays.
        for i in range(8):
            a=i*pi/4
            if i!=2:
                line((30+21*cos(a),26+21*sin(a)),(30+26*cos(a),26+26*sin(a)),1.9)
        for r,c,z in ((16,ink,6.1),(14.2,paper,6.65)):
            stamp([*arc(30,26,r,r,pi*.77,pi*2.23),(36,43),(24,43)],c,z)
        wire=[(26,40),(22,29),(29,34),(30,24),(34,32),(38,30),(34,40)]
        for a,b in zip(wire,wire[1:]):
            line(a,b,1.65,ink,7.25)
        rect(24,41,12,10,ink,7)
        rect(27,50,6,2)
        for y in (42,46):
            line((24,y+2),(36,y),2,violet,7.6)
    else:
        raise ValueError(key)
    return m

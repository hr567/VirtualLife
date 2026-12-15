"""Face paint, hair and tailored details in character-local coordinates."""
from math import sin,cos,tau,sqrt,pi
from mesh import INK, IVORY, GOLD, tint
import mesh
from mathutils import Vector


def face(m, job, girl, skin, hair):
    m.surface='porcelain'
    child=job==27
    m.rings((0,0,68),[(-21,4,5),(-19,10,11),(-15,16,16),(-10,20,18.9),
                      (-5,21.8,20),(1,22.4,20.3),(9,21,19.6),(16,15,14),(21,5,6)],skin,32)
    # Each curved stroke lies on the cheek, following the turn into the temple.
    def depth(x,z):
        ry = 20.25-.015*(z-67)**2
        return -ry*sqrt(max(.08,1-(x/22)**2))
    iris = '396889' if job in (1,11,15,22,27) else '905234' if girl else '664136'
    level = 63.6 if child else 64.5
    for side in (-1,1):
        x = 8.35*side
        a=side*.37
        m.oval((side*21,-1,63),(3.6,3,5),skin,n=12)
        m.oval((side*22,-3,63),(1.7,1.2,2.8),'df916c',n=10)
        # Warm sclera, umber liner, shaded iris, two painted catchlights.
        m.oval((x,-18.08,level),(5.18,1.65,6.9),IVORY,(0,0,a))
        m.oval((x,-18.98,level+.35),(3.98,1.23,6.32),INK,(0,0,a))
        m.oval((x+.08*side,-19.55,level-2),(3.22,.61,3.54),iris,(0,0,a),12)
        m.oval((x,-19.86,level+.7),(2.58,.53,4.19),'221923',(0,0,a),12)
        m.oval((x-1.32,-20.45+side*.52,level+3),(1.41,.54,1.67),'ffffff',n=10)
        if not mesh.LOW:
            m.oval((x+1,-19.93+side*.4,level-3),( .74,.42,.71),'f5e1b2',n=8)
        for line,radii,c in [
            ([(3.5,1.9),(5,5.35),(8,6.75),(11.5,6.05),(14.5,5.4 if girl else 3.3)],
              [.26,.72,1.02,1.12,.15],INK),
            ([(3.4,8.6),(7,9.6),(11,9.5),(14,8.7)],
              [.36,1.02,.88,.13],tint(hair,.44))]:
            points=[(side*u,depth(u,level+v)-.8,level+v) for u,v in line]
            m.sweep(points,radii,c)
        m.oval((side*13.2,-15.32,59.3),(2.75,.64,1.22),'f9a083',(0,0,side*.68),10)
    m.sweep([(-2.75,-17.35,55.4),(-1,-17.5,54.75),(1,-17.5,54.75),(2.75,-17.35,55.4)],
            [.15,.53,.53,.15],'9c463b')
    m.oval((0,-19.63,59.8),(.95,.87,.69),tint(skin,.99),n=10)


def locks(m, job, girl, hair, shade, shine, hat):
    m.surface='hair'
    top = 92 if hat else 97
    m.oval((0,5,73),(23.7,20.5,top-73),shade,n=24)
    m.oval((0,2,78),(24.7,21.8,top-78),hair,n=28)
    flip=-1 if job in (3,9,12,18,26,29) else 1
    hood=girl and job==10
    for s in (() if hood else (-1,1)):
        m.sweep([(s*17,-4,83),(s*19,-8,78),(s*20,-10,71),(s*18,-12,62 if girl else 65)],
                [5,5.7,5,.25],hair,12)
    # Locks taper into the parting. Flatten the crown under uniform caps.
    for i in (range(-1,2) if hood else range(-2,3)):
        x=i*7*flip
        z=69+abs(i)*2+(3 if job in (2,8,19) else 0)
        edge=abs(i)*2.1
        m.sweep([(x+flip*4,-20+edge,z),(x+2*flip,-18.8+edge,z+5),
                 (x,-16+edge,82),(x*.76-flip*3,-11+edge,top-6-abs(i)*1.76),
                 (x*.25-flip*5,.5,top-.5)],
                 [.18,3.1,5.5,5.6,2],tint(hair,1+.045*(i%3)),12)
        if not mesh.LOW and not hat:
            m.sweep([(x+2*flip,-21.74+edge,z+5),(x,-21.15+edge,82),
                      (x*.76-flip*3,-14.4+edge,top-5-abs(i)*1.76)], [.1,.58,.1],shine,6)
    long=girl and job in (2,7,10,13,15,16,18,20,21,24) or not girl and job in (12,15)
    for i in (() if hood else range(-4,5)):
        a=i*.345
        def p(r,z,shift=0):
            return (r*sin(a+shift),r*cos(a+shift)+2,z)
        length=(41 if long else 51 if girl and job in (8,9,12,28) else 56)+abs(i)+(i%3)*1.6
        m.sweep([p(18,length,-.07),p(19,length+6),p(21,69),p(20,79),
                 p(14,top-5),p(5,top-2)], [.3,4.2,5.2,5.4,4.8,2.2],
                tint(hair,.84+.045*(i%4)),10)
    if girl and job in (1,3,4,6,11,14,22,23,25,27):
        for s in ([-1,1] if job in (1,3,27) else [0]):
            m.oval((s*18,14,87),(8,8,9),shine)
            m.oval((s*21,17,84),(7.8,8.3,3.8),'c24646' if job==1 else GOLD,n=12)
            m.sweep([(s*18,15,86),(s*24,20,79),(s*27,24,66),(s*23,22,57)],
                    [4,7.5,5.8,.28],hair,14)


def tailor(m, job, girl, coat, width):
    seam=tint(coat,.69)
    trim=IVORY if job not in (1,5,6,10,11,23) else tint(coat,.76)
    m.surface='cloth'
    for s in (-1,1):
        m.sweep([(s*6.4,-4,46),(s*5.3,-7.3,44),(s*2.7,-7.85,39),(s*.9,-7.6,36)],
                [1.1,2.3,1.55,.14],trim)
        if job in (1,2,5,6,9,13,19,24,26):
            m.box((s*6,-7.65,26),(5.2,1.15,6),tint(coat,.91),.48,(0,0,s*.43))
            m.box((s*6,-8.05,28.4),(5.6,1.2,1.25),trim,.22,(0,0,s*.43))
        if job in (3,16,19):
            m.sweep([(s*7,11,27),(s*9,7,41),(s*7,0,47),(s*8,-6,43),(s*8,-5,29)],
                    [1.25,1.55,1.69,1.35,.83],'915633')
        if job in (10,22,23) or girl and job in (20,21):
            m.sweep([(s*20,13.8,8),(s*16,14,19),(s*13,13,34),(s*9,13,42)],
                    [.6,1.35,1.1,.58],GOLD if job==22 else trim)
        if job in (5,6,8,18,20,21,23):
            m.box((s*10,0,46),(7,9,1.9),seam,.5,(0,s*.22,0))
            m.oval((s*10,-2,47),(1.5,1.9,1),GOLD,n=8)
    if job==1:
        m.sweep([(-7,-6,46),(-7,-8,38),(-4,-9,34),(-1,-9,38),(0,-8,45)],
                [.52,.64,.64,.64,.44],'344657')
        m.oval((-4,-9,33),(1.9,.82,1.8),'839ba6',n=10)
    elif job in (2,7,8,9,18,20,21,26,28,29):
        m.rings((0,-8.2,0),[(32,.16,.2),(34,2,.58),(41,1.18,.49),(43,1.76,.61)],
                '8b3547' if job!=28 else '30446c',6)
    elif job in (11,12,14,15,17,22,23):
        for s in (-1,1):
            m.rod((s*2,-8,38),(s*7,-7.4,42),1.5,GOLD,.35)
    m.surface='metal'
    m.box((0,-8.6,29.45),(4.8,1.2,3.55),GOLD,.52)
    m.box((0,-9.25,29.45),(3,.77,1.94),seam,.24)
    m.surface='cloth'
    m.rings((0,0,20),[(0,width+2.3,9.3),(1.55,width+2.1,9.2)],seam)
    m.sweep([(0,8.52,22),(0,7.6,34),(0,8.35,42),(0,6.8,46)],
            [.38,.42,.4,.37],seam,6)

def accessories(m,job,girl,coat,hair):
    """Distinctive shapes checked against both front and rear walking frames."""
    m.bone='Head'
    if job==19:
        # A headphone arch goes over the crown, leaving the fringe visible.
        m.surface='metal'
        points=[(25.5*cos(i*pi/12),-2,68+32*sin(i*pi/12)) for i in range(13)]
        m.sweep(points,[2.4]*len(points),'42608b' if girl else '211b21')
        for s in (-1,1):
            m.oval((s*24,-2,66),(4,8,8),INK)
            m.oval((s*27,-2,66),(2.4,6,6),'54789a' if girl else '648279')
            m.oval((s*29,-2,66),(1,3.2,3.2),GOLD,n=10)
        m.sweep([(-24,-2,66),(-23,-13,60),(-13,-18,58)], [1,.95,.8],INK)
        m.oval((-13,-18,58),(2.6,1.8,1.8),INK,n=10)
    if job==1 and girl:
        m.surface='cloth'
        m.box((0,-20,83),(26,5,11),IVORY,.63,(-.35,0,0))
        for w,h in [(2,8),(8,2)]:
            m.box((0,-23.35,83),(w,1.2,h),'e33a33',.16,(-.35,0,0))
    if job==10 and girl:
        m.surface='cloth'
        # Joined hood and drape. Keep the open side clear of the face.
        m.rings((0,1,0),[(81,28,26),(85,28,25),(92,25,22),(99,17,16),
                          (103,8,8),(104,2,2)],'231d20',32)
        layers=[]
        steps=14 if mesh.LOW else 26
        for z,rx,ry,angle in [(33,24,25,.26),(46,26,27,.47),(67,28,27,.72),
                              (78,28,26,.81),(85,27,24,1.16)]:
            row=[]
            for edge in (0,3):
                for j in (range(steps+1) if edge==0 else range(steps,-1,-1)):
                    a=j*(pi+2*angle)/steps-angle
                    ripple=.55*cos(8*a) if z<67 else 0
                    row.append(Vector(((rx-edge+ripple)*cos(a),1+(ry-edge+ripple)*sin(a),z)))
            layers.append(row)
        m.loft(layers,'231d20')
        m.sweep([(-18,-18,80),(-10,-23,81),(0,-25,81),(10,-23,81),(18,-18,80)],
                [.52,1.47,1.63,1.47,.52],IVORY)
    if job==16 and girl:
        # A short parasol above the ochre travel hat.
        m.surface='timber'
        m.rod((11,11,43),(4,3,112),1.4,'684734')
        m.surface='cloth'
        m.rings((4,3,0),[(106,34,34),(112,31,31),(121,18,18),(125,4,4)],'fff0ac',32)
        m.oval((4,3,125),(2.4,2.4,2.6),GOLD)
        for j in range(8):
            a=tau*j/8
            m.sweep([(4+r*cos(a),3+r*sin(a),z) for z,r in [(106,34),(112,31),(121,18),(125,4)]],
                    [.8,.72,.61,.44],'b49860',6)
    if job==11 and not girl:
        m.surface='cloth'
        m.rings((0,0,0),[(69,25,23),(74,25,23)],'31238c',28)
    if job in (17,26,29) and girl:
        m.surface='hair'
        length={17:43,26:48,29:26}[job]
        for s in ([-1,1] if job==29 else [0]):
            x=13*s
            m.sweep([(x,13,70),(x,23,62),(x+2,26,length+6),(x+4,25,length)],
                    [4,5 if job!=26 else 2,3.2,.15],hair,10)
            if job==29:
                for z in range(33,65,7):
                    m.oval((x+1,24,z),(4.5,4.5,5.2),tint(hair,1.04),n=10)
            m.oval((x,21,62),(5,5,2),'c3483d',n=10)
    if job in (2,8,18,28):
        m.bone='Sleeve.R'
        m.surface='timber'
        if girl and job==28:
            m.box((-16,-4,15),(6,18,12),'633e24',.24)
            m.box((-19,-4,18),(1.7,18,5),'85603c')
            m.box((-20,-4,16),(1,3,3),GOLD)
            m.sweep([(-16,-9,20),(-16,-8,24),(-16,-1,24),(-16,0,20)],[1,1,1,1],INK)
        else:
            book='976440' if job in (18,28) else '407190'
            m.box((-15,-4,22),(3.65,15,18),IVORY,.18)
            for s in (-1,1):
                m.box((-15+s*2,-4,22),(.72,16,19),book)
            m.box((-15,3.5,22),(4.5,1.1,19),book)
            m.box((-17.5,-4,25),(.58,8,2.3),GOLD)
    if job==27:
        m.bone='Body'
        m.surface='cloth'
        m.box((0,11,36),(21,11,21),'ffcd46' if girl else '85512c',.58)
        m.box((0,16,36),(19,4,13),'ffd96b' if girl else '9d683b',.59)
        m.box((0,18,33),(4,1.3,4),GOLD)
        for s in (-1,1):
            m.sweep([(s*6,11,29),(s*8,8,40),(s*8,0,47),(s*8,-6,42),(s*9,-6,31)],
                    [1.5,1.5,1.75,1.45,1.22],'cc9845')
    if job==25:
        m.bone='Boot.L'
        m.surface='metal'
        for i in range(6):
            m.oval((6,4+3*i,6),(1.5,2.6,1.9),INK,n=8)
        m.oval((6,25,8),(8,8,8),'272529')


"""Board relief and street furniture. XY input is in quarter-scale plan pixels."""
from math import pi, tau, atan2, sin, cos, hypot
import mesh
from mesh import Mesh, GOLD, IVORY, tint

TILT=.56
# Substrate, kerb, paving, canopy, accent
PALETTES={
    'park':('91d66d','f8dd9b','e5ac75','33ad70','ff6565'),
    'play':('394472','7970bc','596297','5a89c7','ff63ad'),
    'study':('afda8b','fff3d8','d3bca4','549e55','ff965d'),
    'social':('9bd4a0','fff2d4','b6bfd4','3d976f','ff8e68'),
    'business':('375972','8795b8','525c85','268778','ffbe67'),
    'desert':('f1c17d','ffdda1','cd9065','5bab60','e65d49'),
    'acient':('bacc7a','edd49e','af9c6d','63893e','dd8c48'),
    'lost':('97bf8d','d7dabe','a69e98','426f50','d75a46')
}
RIVERS=[
    [(222,-20),(253,46),(256,109),(301,147),(341,119),(376,70),(424,58),(458,88),(452,146),(390,179),(331,223),(310,270),(352,290),(404,327),(464,342),(530,373),(575,368),(638,304)],
    [(568,344),(565,414),(530,451),(462,443),(403,475),(388,527),(338,589),(341,650)]
]


def feature(kind,c):
    m=Mesh()
    if kind=='garden':
        m.surface='leaf'
        m.rings((0,0,0),[(-7,45,45),(0,49,49),(9,46,46),(18,35,35)],'428963',16)
        for i in range(5):
            a=tau*i/5
            x,y=29*cos(a),29*sin(a)
            m.oval((x,y,27),(21,20,18),'73bf55',n=10)
            m.oval((x,y,42),(10,10,9),c,n=10)
            if not mesh.LOW:
                for j in range(4):
                    b=j*pi/2+a
                    m.oval((x+8*cos(b),y+8*sin(b),43),(6,6,5),IVORY,n=8)
        m.oval((0,0,42),(19,19,18),'9fdb63',n=12)
    elif kind=='avenue':
        m.surface='timber'
        m.rod((0,0,-2),(0,0,68),7,'9d6144',4)
        for i in (-1,1):
            m.rod((0,0,38),(19*i,0,64),4,'8f6444',2)
        m.surface='leaf'
        for x,y,z,r,t in [(0,0,76,34,.96),(-19,-2,64,22,1.08),(19,-7,63,23,1.12),(4,-14,86,23,1.19)]:
            m.oval((x,y,z),(r,r,r*1.04),tint(c,t),n=12)
        for i in range(5):
            m.oval((-22+10*i,-23,66+6*sin(i*5)),(3.3,4,4),GOLD,n=8)
    elif kind=='promenade':
        m.surface='metal'
        for a,b,r,s in [(0,9,17,'444876'),(9,67,5,'474664'),(65,70,12,GOLD),(70,76,20,'57537b')]:
            m.rod((0,0,a),(0,0,b),r,s)
        m.surface='glass'
        m.oval((0,0,86),(22,22,18),'fff8ca',n=14)
        m.rod((0,0,97),(0,0,108),22,'375079',5,n=12)
        m.oval((0,0,110),(5,5,6),GOLD,n=8)
        m.surface='cloth'
        m.box((17,0,55),(25,4,29),c,.3)
        m.box((17,0,70),(36,5,4),GOLD)
        m.oval((17,-2,55),(7,1.5,8),IVORY,n=8)
    elif kind=='sedan':
        m.surface='metal'
        rot=(0,0,pi/4)
        def body(z,w,d,h,paint):
            m.box((0,0,z),(w,d,h),paint,.66,rot)
        body(17,89,45,22,c)
        body(29,57,42,22,'325378')
        body(40,48,39,6,c)
        body(32,4,43,14,c)
        for x in (-28,28):
            for y in (-20,20):
                m.rod(((x-y)*.707,(x+y)*.707,11),((x-y*1.2)*.707,(x+y*1.2)*.707,11),10,'29365a',n=12)
                m.oval(((x-y*1.21)*.707,(x+y*1.21)*.707,11),(5,5,5),IVORY,n=8)
                m.oval(((x*1.55-y*.65)*.707,(x*1.55+y*.65)*.707,19),(4,4,4),IVORY,n=8)
    elif kind=='rock':
        for x,y,z,r in [(0,8,33,31),(18,-11,19,22),(-29,-6,11,17)]:
            m.rings((x,y,-5),[(0,r,r),(z*1.3,r*.92,r*.95),(z*1.75,r*.59,r*.6)],c,8,(0,.13,.1),False)
    else:
        raise ValueError(kind)
    return m


def district(name,data,put,occupied,centers):
    ground,curb,road,leaves,accent=PALETTES[name]
    w=data['dimensions']['width']/4
    h=data['dimensions']['height']/4
    # Deep skirt covers the extra viewport exposed during camera movement.
    m=Mesh()
    m.surface='plaster'
    m.box((2*w,-2*h/TILT,-34),(w*4+4800,h*4/TILT+4800,36),ground)
    m.object('ground-'+name)

    def path(m,path,width,z,depth,color):
        for (x1,y1),(x2,y2) in zip(path,path[1:]):
            dx,dy=x2-x1,(y1-y2)/TILT
            m.box(((x1+x2)*2,-(y1+y2)*2/TILT,z-depth/2),
                  (4*hypot(dx,dy)+width*1.8,width*4,depth),color,.31,(0,0,atan2(dy,dx)))

    # Subdivide the shoreline before adding the banks. The river is a
    # single contour so corners no longer expose rectangular end caps.
    def channel(m,pts,width,z,c):
        pts=[(4*x,-4*y/TILT) for x,y in pts]
        for _ in range(2 if mesh.LOW else 3):
            pts=[pts[0]]+[(x+t*(u-x),y+t*(v-y)) for (x,y),(u,v) in zip(pts,pts[1:]) for t in (.25,.75)]+[pts[-1]]
        for band,dye,height in [(1.20,'f3d393',z-3),(1.10,'8be4df',z-1.5),(1,c,z)]:
            bank=[]
            for j,(x,y) in enumerate(pts):
                a,b=pts[max(0,j-1)],pts[min(j+1,len(pts)-1)]
                angle=atan2(b[1]-a[1],b[0]-a[0])+pi/2
                r=2*width*band*(1+.035*sin(j*.61))
                bank.append((r*cos(angle),r*sin(angle)))
            outline=[(x+s*dx,y+s*dy) for s in (-1,1)
                     for (x,y),(dx,dy) in list(zip(pts,bank))[::-s]]
            m.loft([[(x,y,k) for x,y in outline] for k in (height-4,height)],dye,False)
    water=Mesh()
    if name in ('play','desert','acient'):
        water.surface='glass'
        if name=='play':
            for offset in (-1,1):
                path(water,[(-160,240+offset*264),(320,240+offset*264-269),(800,240+offset*264)],120,-11,4,'267cb0')
                path(water,[(-160,240+offset*264),(320,240+offset*264+269),(800,240+offset*264)],120,-11,4,'267cb0')
            path(water,[(-30,224),(151,122),(167,-30)],54,-10,4,'2577ad')
        elif name=='desert':
            channel(water,[(-300,233),(38,383),(212,474),(451,525),(801,715)],190,-10,'36badd')
        else:
            for stream in RIVERS:
                channel(water,stream,31,-9,'53bed2')
            channel(water,[(655,267),(633,400),(580,524),(426,636)],148,-11,'52b2d5')
        water.object('water')
    if name=='play':
        # Night pier, set above the water with a luminous safety stripe.
        deck=Mesh()
        for z,size,c in [(-13,2490,'35466e'),(-10,2470,'44c8e5'),(-8,2452,'525785')]:
            deck.box((1280,-960/TILT,z),(size,size,4),c,.6,(0,0,pi/4))
        deck.object('deck')
    plaza=Mesh()
    plaza.surface='plaster'
    # Curbs following the precise original branch graph, including shortcuts.
    seen=set()
    for chip in data['chips']:
        a=centers[chip['column'],chip['row']]
        for neighbour in chip['next']:
            b=centers[neighbour['column'],neighbour['row']]
            if (b,a) in seen or hypot(b[0]-a[0],b[1]-a[1])>32:
                continue
            seen.add((a,b))
            path(plaza,[a,b],32,-5,10,curb)
            path(plaza,[a,b],29,-3,5,road)
    # Paths to destinations off the board.
    for x,y,r in occupied:
        if r<9:
            continue
        nearest=min(centers.values(),key=lambda p:hypot(p[0]-x,(p[1]-y)/TILT))
        if hypot(x-nearest[0],(y-nearest[1])/TILT)<121:
            path(plaza,[(x,y),nearest],11,-9,6,curb)
        plaza.rings((x*4,-y*4/TILT,0),[(-16,4*r,4*r),(-5,4*r,4*r),(-2,3.86*r,3.86*r)],curb,24)
    plaza.object('paving')
    # Small parks and side streets fit in the gaps between measured landmarks.
    blocking=[(x,y,17) for x,y in centers.values()]+occupied
    def clear(x,y,r):
        return all((x-u)**2+((y-v)/TILT)**2>(r+s)**2 for u,v,s in blocking)
    urban=name in ('study','business','social','lost')
    for j in range(1,int(h/23)+1):
        for i in range(int(w/34)+1):
            x=34*i+17*(j%2)
            y=23*j
            k=(i*7+j*11+i*j*3)%19
            if name=='desert' and y>265+x*.49 or name=='play' and abs(y-240)+abs(x-320)*TILT>230:
                continue
            if name=='acient' and (any(hypot(x-u,y-v)<27 for ch in RIVERS for u,v in ch) or x>543 and y>372):
                continue
            dist=min(hypot(x-u,(y-v)/TILT) for u,v in centers.values())
            if urban and k in (2,5,9,14,16,18) and dist>60:
                prop=('office' if name=='business' or name=='study' and k%2 else 'villa',
                      34,31 if name=='business' else 22,('6dbddc','ed9664','5196ac','777ac6')[k%4])
            elif name=='park' and k%5==1 and dist>53:
                prop=('toy',26,18,'ff9475' if k<10 else '62c4ed')
            elif name in ('desert','acient'):
                prop=('rock',21,17,'ba8556' if name=='desert' else 'b99964') if k%3 else ('palm',19,27,leaves)
            elif k%4==0 and dist<67 or name=='play' and k%3==2:
                prop=('promenade',8,22,accent)
            elif urban and k%6==3:
                prop=('sedan',19,16,accent if k<9 else '65c9e5')
            elif k%3==1 or dist<39:
                prop=('garden',11,14,accent)
            else:
                prop=('avenue',19,18+3*(k%3),leaves)
            kind,width,height,color=prop
            r=width*.52
            if not clear(x,y,r) or not clear(x,y-height*.54,r*.87):
                continue
            put(kind,x,y,width,height,color)
            blocking.append((x,y,r))
    # Clusters on the verge, outside the movement lane. Each cluster uses a
    # single shared mesh and stays below the silhouette of the nearest token.
    if name in ('park','study','social','business','lost'):
        for k,(x,y) in enumerate(centers.values()):
            s=1 if k%2 else -1
            for u,v in [(x+27*s,y+3),(x-2,y+16*s)]:
                if clear(u,v,6):
                    put('garden',u,v,8,8,'ffe87c' if k%2 else 'fc8a6a')
                    blocking.append((u,v,6))
                    break

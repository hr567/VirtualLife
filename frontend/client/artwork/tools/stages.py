"""Original miniature sets. Stage coordinates follow the game, not the browser."""
from math import pi, sin, cos, tau
from mesh import Mesh, GOLD, IVORY, tint
from maps import TILT, kit
from districts import feature
import mesh

ARCADE=['hammer','tracking','gas','fire','firebee','fist']
SETS=['studio','mixer','wardrobe','gallery','folio','reels','final','choice']+['arcade-'+s for s in ARCADE]
NAVY='253761'
CYAN='62e3e4'
CORAL='ff735a'


def put(m,label,x=0,y=0,s=1):
    ob=m.object(label)
    ob.location=(x,-y/TILT,0)
    ob.scale=(s,s,s)
    return ob


def floor(color,w=640,h=480,name='ground',wide=False):
    m=Mesh()
    m.surface='plaster'
    m.box((w/2,-h/(2*TILT),-18),(w+(2100 if wide else 6),h/TILT+12,30),color,.3)
    put(m,name)


def landmark(kind,x,y,size,c):
    obj=feature(kind,c) if kind in ('avenue','garden','promenade','rock','sedan') else kit(kind,c)
    put(obj,kind,x,y,size/100)


def fence(m,x,y,length):
    m.surface='timber'
    for i in range(int(length/27)+1):
        m.box((x+i*27,-y/TILT,16),(10,10,32),'8a5b4a',.44)
        m.oval((x+i*27,-y/TILT,33),(5,5,4),GOLD,n=8)
    for z in (9,22):
        m.box((x+length/2,-y/TILT,z),(length,6,6),'d79962',.22)


def battle(n):
    floor(['97a2b0','edc184','737e97','e6ccb4','777785','90a2b3','e9b079','ce946a','edd6a5'][n])
    m=Mesh()
    m.surface='plaster'
    if n in (0,2,4,5):
        for s in (-1,1):
            y=-430+s*359
            m.box((320,y,1),(900,153,8),'f7daba')
            m.box((320,y-s*71,4),(900,14,9),IVORY)
            for x in range(-20,701,48):
                m.box((x,y+9,5),(44,103,5),'f7e7cd')
        if n in (2,4):
            for i in range(11):
                m.box((320,-119-i*61,0),(210,33,3),IVORY,.15,(0,0,.39))
        else:
            for i in range(8):
                m.box((i*92,-422,0),(44,8,2),IVORY)
        if n==0:
            landmark('hall',512,54,203,'ff9662')
            landmark('kiosk',60,65,133,'36b8bd')
            landmark('sedan',105,408,90,'ff5d5c')
        else:
            for x in (36,126,525,613):
                landmark('avenue',x,56,116,'4da55c')
            fence(m,200,44,243)
            landmark('garden',590,449,71,CORAL)
    elif n in (1,3):
        if n==3:
            for i in range(10):
                for j in range(14):
                    m.box((70*i,-70*j,0),(68,68,4),('f6debd','ffefd4')[(i+j)%2])
        else:
            fence(m,0,69,660)
            for x in range(-20,721,97):
                landmark('avenue',x,38,120,'479c63')
        for x,y in ((44,63),(605,448),(580,71)):
            landmark('garden',x,y,84,'fd6956')
    elif n in (6,7):
        water=Mesh()
        water.surface='glass'
        water.box((200,-807,0),(980,112,4),'3fbad0',.23,(0,0,-.24))
        put(water,'water')
        for x,y in [(22,355),(114,411),(275,486),(492,533),(290,29),(117,51)]:
            landmark('rock',x,y,92,'ab6953' if n==6 else 'aa5943')
        if n==7:
            for x in (65,495):
                landmark('palm',x,83,116,'55a750')
    else:
        for i in range(9):
            for j in range(12):
                m.box((84*i+(42 if j%2 else 0),-81*j,-1),(82,79,6),('d9c290','eedbb4','dbc8a8')[(i+j)%3],.4)
        landmark('ruin',108,64,183,'e1b577')
        landmark('obelisk',61,471,80,'ad795a')
    if m.points:
        put(m,'plaza')


def die(m,x,y,z,size):
    m.surface='porcelain'
    m.box((x,y,z),(size,size,size),IVORY,.26,(0,0,pi/4))
    for i in (-1,0,1):
        m.rod((x,y+i*size*.34,z+size*.49),(x,y+i*size*.34,z+size*.51),size*.079,CORAL,n=20)
    for side in (-1,1):
        for i,j in ([(-1,1),(1,-1)] if side==1 else [(-1,1),(-1,-1),(1,1),(1,-1),(0,0)]):
            a=side*size*.354+i*size*.16
            b=-size*.354+side*i*size*.16
            m.rod((x+a,y+b,z+j*size*.21),(x+a+side,y+b-1,z+j*size*.21),size*.08,NAVY,n=18)


def studio():
    floor('87d986',wide=True)
    m=Mesh()
    m.surface='plaster'
    for j in range(6):
        m.box((310,-401-75*j,-1),(3150,74,6),'e2bf8d' if j%2 else 'fbd69b',.5)
    for y in (-361,-823):
        m.box((310,y,3),(3150,11,9),IVORY)
    for x in range(-700,1401,85):
        m.box((x,-582,5),(46,11,7),IVORY,.54)
    die(m,514,-628,66,106)
    die(m,598,-731,39,63)
    put(m,'promenade')
    for x,c in [(-415,CORAL),(-204,'36a7bd'),(43,'5baed9'),(299,'ff9c63'),(585,'f45e72'),(811,'6184dd'),(1091,'43bba3')]:
        landmark('villa' if x%3 else 'hall',x,149,225,c)
        landmark('avenue',x-116,174,142,'3ebc72')
        landmark('garden',x-81,207,59,CORAL)
        landmark('promenade',x+(35 if x==43 else 98),211,90,c)
    for x in (-290,-39,701,923):
        landmark('avenue',x,409,215,'62ac47')
        landmark('garden',x+68,437,76,'ff8b72')
    for x in (58,381):
        landmark('garden',x,480,93,'fb8069')
    # A miniature of the player on a brass and turquoise display pedestal.
    podium(134,398,102)


def podium(x,y,r):
    m=Mesh()
    m.surface='metal'
    for z,t,c in [(0,1,NAVY),(5,.99,GOLD),(10,.94,'169eba'),(21,.96,CYAN),(24,.92,'f5efcf')]:
        m.rings((0,0,z),[(0,r*t,r*t),(4,r*t,r*t),(6,r*t-2,r*t-2)],c,48)
    put(m,'plinth',x,y)


def cabinet(name):
    if name=='wardrobe':
        floor('63c7c4',275,435)
        for x in (11,265):
            landmark('avenue',x,172,118,'368969')
            landmark('garden',x,203,54,CORAL)
        podium(135,325,109)
        return
    m=Mesh()
    m.surface='metal'
    if name=='mixer':
        # Preserve the native volume and style selector surfaces.
        for s in (-1,1):
            x=320+s*242
            for z,r,c in [(0,40,NAVY),(5,34,CYAN),(10,30,'396690'),(13,20,NAVY),(16,13,GOLD)]:
                m.rod((x,-189,z),(x,-189,z+6),r,c,n=32)
            die(m,x,-593,31,55)
        put(m,'neon')
        return
    if name=='choice':
        for s in (-1,1):
            landmark('promenade',320+s*289,365,125,'ef8c56')
            landmark('garden',320+s*285,432,62,CORAL)
        return
    # The original artwork fits inside this empty aperture. No geometry crosses the print.
    c=GOLD if name=='folio' else CYAN
    for s in (-1,1):
        x=320+s*336
        y=240+s*256
        m.box((x,-240/TILT,0),(28,520/TILT,18),NAVY,.5)
        m.box((x,-240/TILT,11),(12,520/TILT,6),c,.5)
        m.box((320,-y/TILT,0),(664,26/TILT,16),NAVY,.48)
        m.box((320,-y/TILT,10),(664,9/TILT,6),c,.5)
        for k in range(8):
            m.oval((x,-(21+62*k)/TILT,16),(5,5,5),IVORY,n=10)
        for t in (-1,1):
            m.oval((x,-(240+t*256)/TILT,11),(17,17,11),GOLD,n=20)
    put(m,'neon')


def arcade(name):
    m=Mesh()
    floor({'firebee':'192452','fist':'8d9cb0','fire':'46445d','tracking':'93da66','gas':'4fc7cf','hammer':'88c455'}[name],
          433,348,'water' if name=='gas' else 'ground')
    if name=='firebee':
        m.surface='glass'
        for j in range(86):
            x=(53+137*j)%433
            y=(59*j+43*j*j)%348
            r=2.3 if j%9==0 else 1
            m.oval((x,-y/TILT,2),(r,r,r),('77a4ff','cdd8ff','77f9fc')[j%3],n=7)
        m.oval((46,-130,13),(38,35,35),'664ca1',n=24)
        for i in range(32):
            a=i*tau/32
            b=(i+1)*tau/32
            m.rod((46+50*cos(a),-130+43*sin(a),14),(46+50*cos(b),-130+43*sin(b),14),2.5,'b59bed')
        put(m,'neon')
        return
    if name=='hammer':
        # Native target rectangles, relative to (102,59).
        for x,y in [(129,273),(266,275),(403,275),(104,203),(242,203),(379,203),(137,133),(266,133),(394,134)]:
            for h,r,c in [(0,54,'50914a'),(7,49,'d28a4d'),(12,45,'ffe3a7'),(15,37,'664542'),(16,31,'412d42')]:
                m.rings((x-42,-(y+1)/TILT,h),[(-5,r,r),(0,r,r),(2,r-2,r-2)],c,32)
        fence(m,-1,51,452)
    elif name=='fist':
        for i in range(9):
            m.box((24+i*48,-65,23),(46,123,69),'ffdfa8')
            m.box((24+i*48,-128,34),(20,4,34),NAVY)
            m.box((24+i*48,-128,53),(26,6,4),IVORY)
        m.box((216,-64,61),(456,146,12),'64729e')
        for x in (34,394):
            landmark('avenue',x,109,108,'40955b')
        fence(m,0,121,430)
        for x in (12,421):
            for j in range(6):
                m.box((x,-365,8+13*j),(48,229,12),'ac947d' if j%2 else 'cab49e',.38)
            m.box((x,-365,87),(54,235,11),IVORY,.38)
            m.oval((x,-270,110),(12,12,21),GOLD)
    elif name=='fire':
        for i in range(13):
            x=i*36
            depth=-54-20*cos(i*4)
            m.rod((x,depth,0),(x+10,depth,146),23,'37345a',15)
            m.oval((x,depth-19,48),(45,41,39),('474778','434068','48548c')[i%3])
        for j in range(5):
            for s in (-1,1):
                m.oval((218+s*(210-6*j),-81-76*j,15),(39,46,32),'383e60')
        for i in range(22):
            m.oval(((i*39)%433,-91-i*9,13),(2,2,2),'ffcf86',n=8)
        for i in range(6):
            a=i*pi/6
            m.rod((113-48*cos(a),-470-48*sin(a),6),(113+48*cos(a),-470+48*sin(a),12),8,'a66239')
        for x in (16,394):
            landmark('rock',x,250,86,'5b5684')
    else:
        fence(m,0,61,450)
        if name=='gas':
            for s in (-1,1):
                for j in range(6):
                    landmark('rock',216+s*(210-13*sin(j*2)),95+j*55,64,'487d76')
                for j in range(3):
                    m.oval((221+144*s,-260-j*126,3),(26,27,6),'77b855')
                m.surface='leaf'
                for j in range(18):
                    x=216+s*(142+4*j)
                    y=-624+12*sin(j)
                    m.sweep([(x,y,0),(x-11*s,y+7,34),(x-27*s,y,45+17*sin(4*j))],
                            [2,7,.5],('21865a','73b64b','4c993f')[j%3])
        else:
            for x in (24,87,358,405):
                landmark('garden',x,332,60,'fc7e46')
    if name!='fire':
        for x in range(-20,520,77):
            landmark('avenue',x,47,95,'42ae68')
    put(m,'arcade')


def skyline():
    floor('283473',name='sky')
    m=Mesh()
    m.surface='glass'
    for i in range(28):
        x=(i%14)*52-16
        y=-490-(i//14)*248
        height=(i*37)%143+57
        if i>13 and 132<x<508:
            continue
        if i%3==0:
            m.box((x,y,height+14),(28,61,26),'64669c',.34)
            m.rod((x,y,height+21),(x,y,height+69),3,'eac1ff',1)
            m.oval((x,y,height+69),(3,3,4),CORAL,n=10)
        m.box((x,y,height/2),(46,98,height),('343565','505893','273154')[i%3],.18)
        m.box((x,y,height),(48,100,8),'665cad',.35)
        m.box((x,y-50,height),(45,4,4),CYAN if i%2 else 'fc8ccd')
        for j in range(9,int(height),18):
            for k in (-13,0,13):
                m.box((x+k,y-50,j),(7,4,9),(GOLD,'81b7ff','ff99be')[(j+i+k)%3])
    for i in range(79):
        m.oval(((i*81+i*i*7)%640,-(i*251+i*i*19)%310-340,2),(1.6,1.6,1.6),IVORY,n=8)
    put(m,'neon')
    podium(320,362,113)


def scene(name):
    if name=='studio':
        studio()
    elif name=='final':
        skyline()
    elif name.startswith('arcade-'):
        arcade(name[7:])
    else:
        cabinet(name)

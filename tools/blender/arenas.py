"""Set dressing measured on the native PM0E plates; the active floor stays clear."""
from mesh import Mesh, IVORY, INK, GOLD
from math import cos,sin,tau
from maps import TILT, kit

def scene(name):
    def put(m,label,x,y):
        obj=m.object(label)
        obj.location=(x,-y/TILT,0)
    if name=='studio':
        # Bevelled, brass pivot of the original clapperboard.
        m=Mesh()
        for radius,c,y in [(13,INK,0),(10,GOLD,-2),(7,INK,-4),(3,'f2d08a',-6)]:
            m.rod((0,y,0),(0,y-2,0),radius,c,n=24)
        m.surface='metal'
        for i in range(8):
            a=i*tau/8
            m.rod((8*cos(a),-4,8*sin(a)),(8*cos(a),-5,8*sin(a)),.85,'f7dfa6',n=8)
        m.box((0,-8,0),(4,.74,1),INK)
        put(m,'hinge',0,0)
        return
    n=int(name[-1])
    if n in (0,4,5):
        m=Mesh()
        m.surface='metal'
        m.rod((0,0,0),(0,0,145),5,'514b41',3)
        m.rod((0,0,144),(42,0,172),4,'5c5e5f')
        m.oval((51,0,172),(27,18,9),'495362')
        m.oval((51,-2,167),(23,17,6),IVORY)
        for h in (8,17,127,144):
            m.rod((0,0,h),(0,0,h+4),6.3,GOLD if h==127 else '31343e')
        m.sweep([(0,0,117),(5,0,136),(31,0,164)],[2.4,2.4,2.5],'6a6c70')
        m.surface='glass'
        m.oval((51,-4,164),(19,13,5),'fff4bf')
        put(m,'streetlight',[541,0,0,0,382,482][n],483)
    elif n==1:
        for x,y in [(476,135),(578,171)]:
            tree=kit('tree','578139')
            put(tree,'canopy',x,y)
    elif n==2:
        m=Mesh()
        m.rod((0,0,0),(0,0,284),6,'55535b')
        m.box((0,0,244),(54,39,125),'bdb9b4',.3)
        for i,c in enumerate(['529545','e8c647','d6322d']):
            m.surface='metal'
            m.oval((0,-20,213+i*35),(18,11,17),INK)
            m.surface='glass'
            m.oval((-4,-29,217+i*35),(4,2,3),IVORY,n=8)
            m.oval((0,-20,210+i*35),(14,9,14),c)
        put(m,'signal',124,480)
    elif n==3:
        for x,y in [(26,429),(187,535)]:
            m=Mesh()
            m.rod((0,0,0),(0,0,285),6,'7c6a53',4)
            m.oval((0,0,286),(9,9,9),GOLD)
            m.surface='metal'
            for z in (6,15,178,264,272):
                m.rod((0,0,z),(0,0,z+6),7,'bc9159',6)
            put(m,'post',x,y)
    elif n in (6,7):
        m=Mesh()
        for x,y,z,size in [(34,5,45,52),(75,26,58,73),(134,56,98,85)]:
            m.surface='plaster'
            for i in range(3):
                m.rings((x-8*i,y,z*.31+size*.38*i),[(0,size*.86,size*.9),
                        (size*.33,size,size),(size*.45,size*.86,size*.95)],
                        ['735131','96663f','a57848'][i],9,rot=(.08,.2,-.4),smooth=False)
            m.oval((x,y,z),(size,size*.86,size*1.2),'926c40',n=12)
        put(m,'bluff',443,133)
    elif n==8:
        m=Mesh()
        for i in range(5):
            m.box((0,0,16*i),(86,85,15),'a79a77')
        m.rod((0,0,78),(0,0,175),31,'d4c6a0')
        m.surface='plaster'
        for z in (80,85,160,167):
            m.rod((0,0,z),(0,0,z+5),35,'dfce9c',36,n=20)
        for i in range(12):
            x,y=30*cos(i*tau/12),30*sin(i*tau/12)
            m.rod((x,y,89),(x,y,160),2.3,'beae83')
        put(m,'column',569,68)

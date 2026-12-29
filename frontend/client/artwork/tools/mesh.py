"""Small, editable Blender mesh library. Units are pixels, Z is up and -Y is front."""
from math import pi, sin, cos, tau
from mathutils import Vector, Euler
from pathlib import Path
import bpy

ROOT = Path.cwd() / "graphics-3d/assets"
LOW = False
PORTRAIT = False
INK, IVORY, GOLD = "271f29", "fff6df", "f7bd54"


def tint(hexcode, value):
    return "".join(f"{min(255,round(int(hexcode[i:i+2],16)*value)):02x}" for i in (0,2,4))


# Order in Blender UV space, bottom row first. The GLB exporter flips V.
SURFACES = ['porcelain','cloth','hair','metal','plaster','timber','leaf','glass']


def atlas():
    path = ROOT / "textures" / "satin.png"
    img = bpy.data.images.new("Pigments", width=128, height=128)
    pixels = []
    for j in range(128):
        for i in range(128):
            u, v = (i%32)/31, (j%64)/63
            band = i//32+4*(j//64)
            x,y = tau*u,tau*v
            signal = (
                1., # polished face and painted features
                .972+.014*cos(x*9+y*13)+.012*sin(x*11-y*14),
                .968+.017*cos(x*7+sin(y))+.011*sin(x*13)+.004*cos(y*3),
                .947+.048*cos(x*2+.4*sin(y)),
                .966+.012*sin(x*7+y*11)+.012*cos(x*9-y*16),
                .928+.035*sin(x*5+sin(y*2))+.02*cos(x*10+sin(y)*3),
                .965+.02*cos(x*4+sin(y*5))+.014*cos(x*2-y),
                .91+.04*cos(x+y)+.05*max(0,cos(x+2*y))**6
            )[band]
            pixels.extend((signal,signal,signal,1))
    img.pixels[:] = pixels
    img.filepath_raw, img.file_format = str(path), "PNG"
    img.save()


def reset():
    bpy.ops.wm.read_factory_settings(use_empty=True)
    bpy.context.preferences.filepaths.save_version = 0
    scene = bpy.context.scene
    scene.render.fps = 24
    scene.frame_start, scene.frame_end = 1, 49
    scene.view_settings.view_transform = 'Standard'
    path = ROOT / "textures" / "satin.png"
    material = bpy.data.materials.new("Eggshell")
    material.use_nodes = True
    nodes, links = material.node_tree.nodes, material.node_tree.links
    shader = nodes.get('Principled BSDF')
    shader.inputs['Roughness'].default_value = .82
    sampler = nodes.new('ShaderNodeTexImage')
    sampler.image = bpy.data.images.load(str(path))
    sampler.image.pack()
    sampler.location = (-610,290)
    links.new(sampler.outputs[0],shader.inputs['Base Color'])
    # glTF multiplies the base texture by COLOR_0. Add the Blender preview
    # multiply after export to avoid baking the same vertex colours twice.


def finish_project():
    tree = bpy.data.materials['Eggshell'].node_tree
    color = tree.nodes.new('ShaderNodeVertexColor')
    color.layer_name, color.location = 'Paint', (-640,-45)
    mix = tree.nodes.new('ShaderNodeMixRGB')
    mix.blend_type, mix.location = 'MULTIPLY', (-340,290)
    mix.inputs[0].default_value = 1
    tree.links.new(tree.nodes.get('Image Texture').outputs[0], mix.inputs[1])
    tree.links.new(color.outputs[0], mix.inputs[2])
    tree.links.new(mix.outputs[0],tree.nodes.get('Principled BSDF').inputs['Base Color'])


class Mesh:
    def __init__(self, *, cap_gain=1.025):
        self.points, self.faces, self.uvs, self.colors, self.smooth, self.groups = [], [], [], [], [], {}
        self.cap_gain = cap_gain
        self.bone = 'Body'
        self.surface = 'porcelain'

    def loft(self, rows, color, smooth=True):
        start = len(self.points)
        first = len(self.uvs)
        n = len(rows[0])
        for row in rows:
            self.points.extend(row)
        count = len(rows)*n
        rgb = tuple(int(color[i:i+2],16)/255 for i in (0,2,4)) + (1,)
        # Paint soft occlusion under each form. A discrete ramp keeps both
        # LODs consistent without baking lighting in camera space.
        for j in range(len(rows)):
            gain = (.89,.97,1.,self.cap_gain)[round(3*j/(len(rows)-1))]
            self.colors.extend([tuple(min(1,c*gain) for c in rgb[:3])+(1,)]*n)
        self.groups.setdefault(self.bone,[]).extend(range(start,start+count))
        for j in range(len(rows)-1):
            for i in range(n):
                a, b = start+j*n+i, start+j*n+(i+1)%n
                self.faces.append((a,b,b+n,a+n))
                u,v,du,dv = i/n,j/(len(rows)-1),1/n,1/(len(rows)-1)
                self.uvs.extend(((u,v),(u+du,v),(u+du,v+dv),(u,v+dv)))
                self.smooth.append(smooth)
        for j,order in [(0,range(n-1,-1,-1)),(len(rows)-1,range(n))]:
            self.faces.append(tuple(start+j*n+i for i in order))
            self.uvs.extend((.5+.5*cos(tau*i/n),.5+.5*sin(tau*i/n)) for i in order)
            self.smooth.append(False)

        # Half-texel inset keeps linear filtering inside the assigned swatch.
        cell = SURFACES.index(self.surface)
        u0,v0 = (cell%4)*32+.5, (cell//4)*64+.5
        self.uvs[first:] = [((u0+31*u)/128,(v0+63*v)/128) for u,v in self.uvs[first:]]

    def sweep(self, spine, radii, color, n=8):
        """Parallel transport a tapered profile along a curved centre line."""
        path = [Vector(p) for p in spine]
        if PORTRAIT and not LOW and len(path)>=3:
            n=max(12,n)
        if not LOW and len(path)>(2 if PORTRAIT else 3):
            # Interpolate between controls without shrinking the silhouette.
            curve, sizes = [path[0]], [radii[0]]
            for j in range(len(path)-1):
                a,b = max(j-1,0),min(j+2,len(path)-1)
                def half(values):
                    return (9*(values[j]+values[j+1])-values[a]-values[b])/16
                curve.extend([half(path),path[j+1]])
                sizes.extend([max(.08,half(radii)),radii[j+1]])
            path,radii=curve,sizes
        axis = (path[1]-path[0]).normalized()
        u = axis.orthogonal().normalized()
        rows = []
        if LOW:
            n = max(4,n//2)
        for j,point in enumerate(path):
            direction = (path[min(j+1,len(path)-1)]-path[max(j-1,0)]).normalized()
            u = axis.rotation_difference(direction) @ u
            v = direction.cross(u)
            axis = direction
            rows.append([point+radii[j]*(u*cos(tau*i/n)+v*sin(tau*i/n)) for i in range(n)])
        self.loft(rows,color)

    def rings(self, pos, profile, color, n=16, rot=(0,0,0), smooth=True):
        if LOW and n>=10:
            n = max(7,n//2)
        matrix, origin = Euler(rot).to_matrix(),Vector(pos)
        self.loft([[origin+matrix@Vector((rx*cos(tau*i/n),ry*sin(tau*i/n),z))
                    for i in range(n)] for z,rx,ry in profile],color,smooth)

    def oval(self, pos, size, color, rot=(0,0,0), n=16):
        x,y,z = size
        if PORTRAIT and not LOW and max(size)>=5:
            n+=4 if max(size)<15 else 8
        bands = 5 if LOW else max(n//2,6)
        profile = [(z*sin(a),x*cos(a),y*cos(a)) for a in
                   (3.09*(i/bands-.5) for i in range(bands+1))]
        self.rings(pos,profile,color,n,rot)

    def box(self, pos, size, color, bevel=.09, rot=(0,0,0)):
        x,y,z = (r*.5 for r in size)
        matrix,origin = Euler(rot).to_matrix(),Vector(pos)
        b = min(x,y,z)*bevel
        rows=[]
        for height,cut in [(-z,b*.65),(-z+b,0),(z-b,0),(z,b*.65)]:
            a,d = x-cut,y-cut
            c = b-cut
            row=[(a,-d+c),(a,d-c),(a-c,d),(-a+c,d),(-a,d-c),(-a,-d+c),(-a+c,-d),(a-c,-d)]
            rows.append([origin+matrix@Vector((u,v,height)) for u,v in row])
        self.loft(rows,color,False)

    def rod(self,a,b,r,color,end=None,n=10):
        a,b = Vector(a),Vector(b)
        end = r if end is None else end
        self.rings(a,[(0,r,r),((b-a).length,end,end)],color,n,(b-a).to_track_quat('Z','Y').to_euler())

    def object(self,name,rig=None):
        mesh = bpy.data.meshes.new(name)
        mesh.from_pydata(self.points,[],self.faces)
        mesh.update()
        mesh.polygons.foreach_set('use_smooth', self.smooth)
        uv = mesh.uv_layers.new(name="Surface")
        uv.data.foreach_set("uv",[v for p in self.uvs for v in p])
        col = mesh.color_attributes.new(name='Paint',type='BYTE_COLOR',domain='POINT')
        col.data.foreach_set('color_srgb',[v for p in self.colors for v in p])
        mesh.materials.append(bpy.data.materials['Eggshell'])
        obj = bpy.data.objects.new(name,mesh)
        bpy.context.collection.objects.link(obj)
        if rig:
            obj.parent = rig
            obj.modifiers.new('Pose','ARMATURE').object = rig
            for part,indices in self.groups.items():
                upper=obj.vertex_groups.new(name=part)
                upper.add(indices,1.,'REPLACE')
                if part.startswith(('Boot.','Sleeve.')) and 'Knee.L' in rig.data.bones:
                    leg=part.startswith('Boot.')
                    lower=obj.vertex_groups.new(name=('Knee.' if leg else 'Elbow.')+part[-1])
                    pivot=rig.data.bones[lower.name].head_local.z
                    # A short blend through the elbow/knee prevents splitting hems.
                    for i in indices:
                        weight=max(0,min(1,(pivot+3-self.points[i][2])/6))
                        if weight:
                            upper.add([i],1-weight,'REPLACE')
                            lower.add([i],weight,'REPLACE')
        return obj


def skeleton(name, flying=False, anchors=None):
    data=bpy.data.armatures.new(name)
    rig=bpy.data.objects.new(name+' armature',data)
    bpy.context.collection.objects.link(rig)
    bpy.context.view_layer.objects.active = rig
    bpy.ops.object.mode_set(mode='EDIT')
    for part,p in [('Body',(0,0,25)),('Head',(0,0,49)),('Sleeve.L',(11,0,43)),
                   ('Sleeve.R',(-11,0,43)),('Boot.L',(6,0,24)),('Boot.R',(-6,0,24))]:
        if anchors and part.split('.')[0] in anchors:
            x,y,z=anchors[part.split('.')[0]]
            p=(-x if part.endswith('.R') else x,y,z)
        bone=data.edit_bones.new(part)
        bone.head=p
        bone.tail=(p[0],0,p[2]+12)
        if part!='Body':
            bone.parent=data.edit_bones['Body']
    if not flying:
        for side,sign in [('L',1),('R',-1)]:
            for joint,parent,x,y,z in [('Knee','Boot',5.4,0,15),('Elbow','Sleeve',12.5,-1,36)]:
                child=data.edit_bones.new(joint+'.'+side)
                child.head=(sign*x,y,z)
                child.tail=(sign*x,y,z+6)
                child.parent=data.edit_bones[parent+'.'+side]
    bpy.ops.object.mode_set(mode='POSE')
    for t in range(49):
        phase=t*tau/24
        attack=sin(pi*max(0,t-24)/24)**4
        swing=sin(phase)*(.42 if t<=24 else .12)
        # Floating silhouettes have short appendages. Keep their roots in the
        # shell, allowing a larger stroke on the two broad winged figures.
        winged=name=='night' or name.endswith(('yb','xr'))
        if flying:
            swing*=.64 if winged else .37
        for b in rig.pose.bones:
            sign = 1 if b.name.endswith('.L') else -1
            b.rotation_mode='XYZ'
            if b.name=='Body':
                b.location=(0, (4*sin(phase) if flying else 2*sin(phase)**2), attack*8)
                b.rotation_euler=(attack*.26,.065*sin(phase)+attack*.29,.045*sin(phase))
                b.keyframe_insert(data_path='location',frame=1+t)
            elif b.name=='Head':
                nod=.42 if flying else 1.
                b.rotation_euler=(nod*(.05*cos(phase*2)-attack*.29),-nod*.09*sin(phase),.03*sin(phase))
            elif b.name.startswith('Knee'):
                bend=max(0,sign*cos(phase))**2
                b.rotation_euler=(.27*bend+.14*attack,0,0)
            elif b.name.startswith('Elbow'):
                b.rotation_euler=(-.12-.19*max(0,-sign*cos(phase))-.24*attack,0,0)
            elif b.name.startswith('Sleeve'):
                reach=(.52 if flying else 1.48) if sign==1 else (.26 if flying else .65)
                flutter=.39 if winged else .13 if flying else .09
                b.rotation_euler=(sign*swing-attack*reach,-sign*flutter*cos(phase),sign*.045*sin(phase))
            else:
                b.rotation_euler=(-sign*swing,0,0)
            b.keyframe_insert(data_path='rotation_euler',frame=1+t)
    rig.animation_data.action.name='Stride 01-25 • Action 25-49'
    bpy.ops.object.mode_set(mode='OBJECT')
    bpy.context.scene.frame_set(1)
    return rig

"""Render one of each unique scene mesh on a turntable from the saved project.
Usage: blender -b -t 4 -P graphics-3d/tools/contact.py -- [artwork root] [destination]
"""
from pathlib import Path
from mathutils import Vector
from math import pi,ceil
import sys
import bpy

args = sys.argv[sys.argv.index('--')+1:] if '--' in sys.argv else []
root = Path(args[0] if args else 'graphics-3d/assets')
images = Path(args[1] if len(args)>1 else 'output/style-review/sets').resolve()
images.mkdir(exist_ok=True,parents=True)


def render(path):
    bpy.ops.wm.open_mainfile(filepath=str(path.resolve()),load_ui=False,use_scripts=False)
    scene=bpy.context.scene
    scene.render.engine='CYCLES'
    scene.cycles.device='CPU'
    scene.cycles.samples=4
    scene.cycles.max_bounces=2
    scene.cycles.use_denoising=True
    scene.render.resolution_percentage=100
    scene.world=bpy.data.worlds.new('Paper')
    scene.world.color=(.81,.82,.88)
    models={}
    for obj in list(scene.objects):
        obj.hide_render=True
        if obj.type=='MESH' and obj.data.polygons and not obj.name.startswith('Reference'):
            models.setdefault(obj.data.name,obj)
    count=len(models)
    columns=min(5,count)
    rows=ceil(count/columns)
    # Focus each kit in a common cell, leaving space between silhouettes.
    for i,source in enumerate(models.values()):
        x,y=i%columns,i//columns
        center=Vector((240*(x-(min(columns,count-y*columns)-1)/2),0,208*((rows-1)/2-y)))
        obj=bpy.data.objects.new('Study '+source.name,source.data)
        scene.collection.objects.link(obj)
        obj.rotation_euler=(.46,0,-.27)
        obj.scale=source.scale
        bpy.context.view_layer.update()
        corners=[obj.matrix_world@Vector(v) for v in obj.bound_box]
        lo=Vector(min(v[k] for v in corners) for k in range(3))
        hi=Vector(max(v[k] for v in corners) for k in range(3))
        factor=min(203/(hi.x-lo.x),181/(hi.z-lo.z))
        obj.scale*=factor
        obj.location=center-(lo+hi)*(.5*factor)
    bpy.ops.object.light_add(type='SUN',location=(-150,-240,340))
    sun=bpy.context.object
    sun.rotation_euler=(-sun.location).to_track_quat('-Z','Y').to_euler()
    sun.data.energy=2.5
    sun.data.angle=.3
    bpy.ops.object.camera_add(location=(0,-2000,0),rotation=(pi/2,0,0))
    camera=bpy.context.object
    camera.data.type='ORTHO'
    camera.data.ortho_scale=max(columns*240,rows*208)
    camera.data.clip_end=5000
    scene.camera=camera
    scene.render.resolution_x=columns*240
    scene.render.resolution_y=rows*208
    scene.render.filepath=str(images/(path.stem+'.png'))
    bpy.ops.render.render(write_still=True)


for group in ('maps','arenas'):
    for path in sorted((root/'blender'/group).glob('*.blend')):
        if len(args)<=2 or path.stem in args[2:]:
            render(path)

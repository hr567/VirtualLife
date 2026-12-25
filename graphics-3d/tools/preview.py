"""Render orthographic turnarounds from the saved projects, using CPU Cycles."""
import bpy
import sys
from math import pi
from mathutils import Vector
from pathlib import Path

root=Path.cwd()
out=root/'output/style-review/models'
out.mkdir(parents=True,exist_ok=True)
names=sys.argv[sys.argv.index('--')+1:] if '--' in sys.argv else []
for path in sorted((root/'graphics-3d/assets/blender').glob('*/*.blend')):
    if path.parent.name not in ('characters','creatures') or (names and path.stem not in names):
        continue
    bpy.ops.wm.open_mainfile(filepath=str(path),load_ui=False,use_scripts=False)
    scene=bpy.context.scene
    scene.render.engine='CYCLES'
    scene.cycles.device='CPU'
    scene.cycles.samples=5
    scene.cycles.max_bounces=2
    scene.cycles.use_denoising=True
    scene.render.resolution_percentage=100
    scene.render.resolution_x,scene.render.resolution_y=1200,360
    scene.world=bpy.data.worlds.new('Paper')
    scene.world.color=(.78,.81,.88)
    obj=bpy.data.objects[path.stem]
    obj.hide_render=True
    for i,yaw in enumerate([0,-pi/4,-pi/2,pi]):
        copy=bpy.data.objects.new('View '+str(i),obj.data)
        scene.collection.objects.link(copy)
        copy.location=((i-1.5)*123,0,0)
        copy.rotation_euler.z=yaw
    bpy.ops.mesh.primitive_plane_add(size=3000,location=(0,0,-.2))
    plane=bpy.context.object
    mat=bpy.data.materials.new('Ground')
    mat.diffuse_color=(.72,.70,.65,1)
    plane.data.materials.append(mat)
    bpy.ops.object.light_add(type='SUN',location=(-150,-240,340))
    light=bpy.context.object
    light.rotation_euler=(-light.location).to_track_quat('-Z','Y').to_euler()
    light.data.energy=2.25
    light.data.angle=.35
    bpy.ops.object.camera_add(location=(0,-700,195))
    cam=bpy.context.object
    center=max(50, max(p.co.z for p in obj.data.vertices)/2)
    cam.location.z+=center-50
    cam.rotation_euler=(Vector((0,0,center))-cam.location).to_track_quat('-Z','Y').to_euler()
    cam.data.type='ORTHO'
    cam.data.ortho_scale=508
    cam.data.clip_end=5000
    scene.camera=cam
    scene.render.filepath=str(out/(path.stem+'.png'))
    bpy.ops.render.render(write_still=True)

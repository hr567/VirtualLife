"""Run from repository root using Blender's --background --python build.py -- [groups]."""
import sys
import time
import json
from pathlib import Path
import bpy
sys.path.insert(0,str(Path(__file__).resolve().parent))
sys.path.insert(0, str(Path.cwd() / 'frontend/client/artwork/tools'))
import mesh
from mesh import ROOT
from characters import character

index=json.loads((Path.cwd()/'frontend/client/artwork/reference/index.json').read_text())
args=sys.argv[sys.argv.index('--')+1:] if '--' in sys.argv else []


def build(group, name, draw):
    if args and not set(args).intersection([name,group]):
        return
    target=ROOT/'blender'/group
    target.mkdir(parents=True,exist_ok=True)
    for mesh.LOW in (False,True):
        mesh.PORTRAIT=group in ('characters','creatures')
        mesh.reset()
        draw(name)
        meshes=[obj.data for obj in bpy.context.scene.objects if obj.type=='MESH']
        assert meshes and all(m.polygons and m.uv_layers and m.color_attributes and not m.validate() for m in meshes), name
        path=ROOT/'exported'/(name+('.mobile' if mesh.LOW else '')+'.glb')
        # Publish complete files only. A renderer or the LFS indexer may
        # still have the preceding version open during a background build.
        pending=path.with_suffix('.pending.glb')
        status=bpy.ops.export_scene.gltf(filepath=str(pending),export_format='GLB',
            export_skins=True,export_animations=True,export_animation_mode='ACTIVE_ACTIONS',
            export_texcoords=True,export_vertex_color='ACTIVE',export_materials='EXPORT',
            export_cameras=False,export_lights=False,export_yup=True,export_frame_range=True)
        assert 'FINISHED' in status
        for retry in range(10):
            try:
                pending.replace(path)
                break
            except PermissionError:
                if retry==9:
                    raise
                time.sleep(.3)
        if not mesh.LOW:
            mesh.finish_project()
            if group == 'maps':
                maps.reference(name)
            bpy.ops.wm.save_as_mainfile(filepath=str(target/(name+'.blend')),compress=True)


mesh.atlas()
for name in index['actors']:
    build('characters',name,character)
from characters import skater
build('characters','skater',skater)
from creatures import creature
for i in range(1,16):
    build('creatures',f'mos{i:02}',creature)
for resource in index['spirits']:
    build('creatures',Path(resource).stem[:3],creature)
for name in ('mouse','mouse-grey','mouse-pink','fish','ember'):
    build('creatures',name,creature)
import maps
for name in maps.DATA:
    build('maps',name,maps.scene)
import arenas
import stages, arcade_cast, toolbar
build('arenas','toolbar',toolbar.draw)
for name in ('cub','comet','mallet','tinder'):
    build('creatures',name,arcade_cast.draw)
for name in stages.SETS:
    build('arenas',name,stages.scene)
for name in [f'battle-{i}' for i in range(9)]:
    build('arenas',name,arenas.scene)

# The hand-authored boss has two matched meshes in one project.
if not args or set(args).intersection({'night', 'creatures'}):
    from night import export_night
    export_night(ROOT/'blender/creatures/night.blend', ROOT/'exported')

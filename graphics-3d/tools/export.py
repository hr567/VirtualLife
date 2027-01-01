"""Re-export hand-edited projects to a staging directory. Never regenerate or modify the sources."""
from pathlib import Path
import sys
import bpy

root = Path.cwd()
out = root / "output/style-review/reexports"
out.mkdir(parents=True, exist_ok=True)
names = set(sys.argv[sys.argv.index("--")+1:]) if "--" in sys.argv else set()
projects = {p.stem:p for p in (root / "graphics-3d/assets/blender").glob("*/*.blend")}
if names.difference(projects):
    raise ValueError("Unknown project names: " + str(names.difference(projects)))

sys.path.insert(0, str(Path(__file__).resolve().parent))
for name in sorted(names or projects):
    if name == 'night':
        from night import export_night
        export_night(projects[name], out)
        continue
    bpy.ops.wm.open_mainfile(filepath=str(projects[name]), load_ui=False, use_scripts=False)
    scene = bpy.context.scene
    scene.frame_set(1)
    bpy.ops.object.select_all(action='DESELECT')
    objects = [obj for obj in scene.objects if obj.type in ('ARMATURE','MESH')
               and not obj.name.startswith('Reference • ')]
    for obj in objects:
        obj.select_set(True)
        if obj.type == 'MESH':
            if not obj.data.uv_layers or "Paint" not in obj.data.color_attributes:
                raise ValueError("Missing Surface UV or Paint colour on " + obj.name)
            if obj.data.validate():
                raise ValueError("Invalid geometry on " + obj.name)
    # The preview graph explicitly multiplies Paint by the packed fabric weave.
    # In glTF this operation is built into the base colour material definition.
    tree = bpy.data.materials['Eggshell'].node_tree
    tree.links.new(tree.nodes['Image Texture'].outputs[0],
                   tree.nodes['Principled BSDF'].inputs['Base Color'])
    for mobile in (False,True):
        if mobile:
            # Apply once per shared mesh. The modifier retains vertex groups
            # and UVs, and is evaluated before posing, in the bind position.
            done = set()
            for obj in objects:
                if obj.type != 'MESH' or obj.data in done or len(obj.data.polygons)<120:
                    continue
                bpy.context.view_layer.objects.active=obj
                linked=[other for other in objects if other.type=='MESH' and other.data==obj.data]
                if len(linked)>1:
                    obj.data=obj.data.copy()
                mod=obj.modifiers.new('Mobile detail','DECIMATE')
                mod.ratio=.46
                bpy.ops.object.modifier_move_to_index(modifier=mod.name,index=0)
                bpy.ops.object.modifier_apply(modifier=mod.name)
                for other in linked:
                    other.data=obj.data
                done.add(obj.data)
        dest=out/(name+('.mobile' if mobile else '')+'.glb')
        result=bpy.ops.export_scene.gltf(filepath=str(dest),export_format='GLB',use_selection=True,
            export_skins=True,export_animations=True,export_animation_mode='ACTIVE_ACTIONS',
            export_texcoords=True,export_vertex_color='ACTIVE',export_materials='EXPORT',
            export_cameras=False,export_lights=False,export_yup=True,export_frame_range=True)
        if 'FINISHED' not in result:
            raise RuntimeError(str(dest))

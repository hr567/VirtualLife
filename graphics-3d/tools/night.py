"""Export the two hand-edited, rigged Asura meshes without overwriting the source."""
from pathlib import Path
import bpy
import numpy as np


def sample(image, uv):
    """Read the packed map at the original UVs, before switching to the game atlas."""
    width, height = image.size
    pixels = np.empty((height, width, 4), dtype=np.float32)
    image.pixels.foreach_get(pixels.ravel())
    x, y = np.clip(uv * (width, height), 0, (width-1, height-1)).astype(int).T
    return pixels[y, x, :3]


def paint(obj, material):
    mesh = obj.data
    if mesh.validate() or not mesh.uv_layers:
        raise ValueError('Invalid geometry on ' + obj.name)
    uv = mesh.uv_layers.active
    coords = np.empty((len(mesh.loops), 2), dtype=np.float32)
    uv.data.foreach_get('uv', coords.ravel())
    nodes = obj.active_material.node_tree.nodes
    maps = {n.image.name.split('_')[1]:n.image for n in nodes if n.type == 'TEX_IMAGE'}
    # The game shades linear vertex colours with its shared 4 x 2 fabric atlas.
    rgb = sample(maps['Albedo'], coords)
    rgb += sample(maps['Emission'], coords)
    rgba = np.ones((len(coords), 4), dtype=np.float32)
    rgba[:, :3] = np.minimum(1, rgb)
    colors = mesh.color_attributes.new(name='Paint', type='BYTE_COLOR', domain='CORNER')
    colors.data.foreach_set('color_srgb', rgba.ravel())
    # Keep glints on metal trim and gems, with a softer finish on the wing membranes.
    metal = sample(maps['MetalRoughness'], coords)[:, 2]
    surface = np.where(metal > .55, 3, 1)
    coords[:, 0] = (surface + .05 + .9 * coords[:, 0]) / 4
    coords[:, 1] = (.05 + .9 * coords[:, 1]) / 2
    uv.data.foreach_set('uv', coords.ravel())
    mesh.materials[0] = material


def export_night(project, out):
    bpy.ops.wm.open_mainfile(filepath=str(project), load_ui=False, use_scripts=False)
    bpy.context.scene.frame_set(1)
    rig = bpy.data.objects['night armature']
    material = bpy.data.materials.new('Eggshell')
    material.use_nodes = True
    tree = material.node_tree
    node = tree.nodes.new('ShaderNodeTexImage')
    node.image = bpy.data.images.load(str(Path.cwd()/'graphics-3d/assets/textures/satin.png'))
    shader = tree.nodes['Principled BSDF']
    shader.inputs['Roughness'].default_value = .82
    tree.links.new(node.outputs[0], shader.inputs['Base Color'])
    rig.hide_set(False)
    desktop, mobile = (bpy.data.objects[name] for name in ('night', 'night.mobile'))
    for obj, name in [(desktop, 'night'), (mobile, 'night.mobile')]:
        bpy.ops.object.select_all(action='DESELECT')
        obj.hide_set(False)
        obj.hide_render = False
        obj.name = obj.data.name = 'night'
        paint(obj, material)
        rig.select_set(True)
        obj.select_set(True)
        bpy.context.view_layer.objects.active = rig
        path = out / (name + '.glb')
        pending = path.with_suffix('.pending.glb')
        status = bpy.ops.export_scene.gltf(filepath=str(pending), export_format='GLB',
            use_selection=True, export_animations=True, export_animation_mode='ACTIVE_ACTIONS',
            export_skins=True, export_vertex_color='ACTIVE', export_frame_range=True,
            export_texcoords=True, export_cameras=False, export_lights=False)
        if 'FINISHED' not in status:
            raise RuntimeError(str(path))
        pending.replace(path)
        obj.name = obj.data.name = 'night.exported'

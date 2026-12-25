//! Reader for the self-contained glTF 2.0 subset used by the Blender library.
//! Nothing here assumes a particular order of accessors, nodes or joint palette.
use bevy::math::{Mat4, Quat, Vec3};
use serde_json::Value;
use std::ops::Range;

pub struct Part {
    pub indices: Range<u32>,
    pub instances: Vec<Mat4>,
    pub surface: u32,
    pub slot: Option<u8>,
    pub center: Vec3,
    pub radius: f32,
}

pub struct Model {
    pub vertices: Vec<[f32; 24]>,
    pub indices: Vec<u32>,
    pub parts: Vec<Part>,
    pub poses: Vec<Vec<Mat4>>,
}

struct File<'a> {
    meta: Value,
    data: &'a [u8],
}

fn index(v: &Value) -> Option<usize> {
    v.as_u64()?.try_into().ok()
}
fn numbers<const N: usize>(v: &Value, default: [f32; N]) -> Option<[f32; N]> {
    if v.is_null() {
        return Some(default);
    }
    let values = v.as_array()?;
    if values.len() != N {
        return None;
    }
    let mut result = default;
    for (d, x) in result.iter_mut().zip(values) {
        *d = x.as_f64()? as f32;
    }
    Some(result)
}

impl File<'_> {
    fn accessor<const N: usize>(&self, id: &Value) -> Option<Vec<[f32; N]>> {
        let a = self.meta["accessors"].get(index(id)?)?;
        let v = self.meta["bufferViews"].get(index(&a["bufferView"])?)?;
        let n = match a["type"].as_str()? {
            "SCALAR" => 1,
            "VEC2" => 2,
            "VEC3" => 3,
            "VEC4" => 4,
            "MAT4" => 16,
            _ => return None,
        };
        let kind = index(&a["componentType"])?;
        let bytes = match kind {
            5121 => 1,
            5123 => 2,
            5125 | 5126 => 4,
            _ => return None,
        };
        let count = index(&a["count"])?;
        let start = index(&v["byteOffset"]).unwrap_or(0);
        let end = start.checked_add(index(&v["byteLength"])?)?;
        let data = self
            .data
            .get(start..end)?
            .get(index(&a["byteOffset"]).unwrap_or(0)..)?;
        let step = index(&v["byteStride"]).unwrap_or(bytes * N);
        if n != N
            || v["buffer"] != 0
            || !a["sparse"].is_null()
            || count == 0
            || count > 2_000_000
            || step < bytes * N
            || (count - 1).checked_mul(step)?.checked_add(bytes * N)? > data.len()
        {
            return None;
        }
        let norm = a["normalized"] == true;
        let mut out = Vec::with_capacity(count);
        for row in data.chunks(step).take(count) {
            let mut values = [0.; N];
            for (dst, src) in values.iter_mut().zip(row.chunks_exact(bytes)) {
                *dst = match kind {
                    5121 => src[0] as f32 / if norm { 255. } else { 1. },
                    5123 => {
                        u16::from_le_bytes(src.try_into().ok()?) as f32
                            / if norm { 65535. } else { 1. }
                    }
                    5125 => u32::from_le_bytes(src.try_into().ok()?) as f32,
                    _ => f32::from_le_bytes(src.try_into().ok()?),
                };
                if !dst.is_finite() {
                    return None;
                }
            }
            out.push(values);
        }
        Some(out)
    }

    fn poses(
        &self,
        nodes: &[Value],
        local: &[Mat4],
        parents: &[Option<usize>],
    ) -> Option<Vec<Vec<Mat4>>> {
        let Some(skin) = self.meta["skins"].get(0) else {
            return Some(vec![vec![Mat4::IDENTITY]]);
        };
        let inverse = self.accessor::<16>(&skin["inverseBindMatrices"])?;
        let joints = skin["joints"].as_array()?;
        if inverse.len() != joints.len() || joints.is_empty() || joints.len() > 128 {
            return None;
        }
        let animation = &self.meta["animations"][0];
        let mut frames = vec![local.to_vec(); 49];
        // Both clips share a timeline in seconds. Resample independent Blender
        // samplers, including constant curves and nonuniform key spacing.
        for channel in animation["channels"].as_array()? {
            let sample = animation["samplers"].get(index(&channel["sampler"])?)?;
            let target = &channel["target"];
            let joint = index(&target["node"])?;
            nodes.get(joint)?;
            let keys = self.accessor::<1>(&sample["input"])?;
            if keys.windows(2).any(|p| p[0][0] >= p[1][0]) {
                return None;
            }
            let path = target["path"].as_str()?;
            let output = &sample["output"];
            let values: Vec<[f32; 4]> = if path == "rotation" {
                self.accessor(output)?
            } else {
                self.accessor(output)?
                    .into_iter()
                    .map(|[x, y, z]| [x, y, z, 0.])
                    .collect()
            };
            if values.len() != keys.len() {
                return None;
            }
            for (i, frame) in frames.iter_mut().enumerate() {
                let t = i as f32 / 24.;
                let b = keys.partition_point(|v| v[0] <= t).min(keys.len() - 1);
                let a = b.saturating_sub(1);
                let k = if a == b {
                    0.
                } else {
                    ((t - keys[a][0]) / (keys[b][0] - keys[a][0])).clamp(0., 1.)
                };
                let (mut scale, mut rot, mut pos) = frame[joint].to_scale_rotation_translation();
                let vec = |i: usize| Vec3::from_slice(&values[i]);
                match path {
                    "rotation" => {
                        rot = Quat::from_array(values[a]).slerp(Quat::from_array(values[b]), k)
                    }
                    "translation" => pos = vec(a).lerp(vec(b), k),
                    "scale" => scale = vec(a).lerp(vec(b), k),
                    _ => return None,
                }
                frame[joint] = Mat4::from_scale_rotation_translation(scale, rot, pos);
            }
        }
        frames
            .iter()
            .map(|frame| {
                joints
                    .iter()
                    .zip(&inverse)
                    .map(|(id, bind)| {
                        let matrix =
                            global(frame, parents, index(id)?)? * Mat4::from_cols_array(bind);
                        matrix.is_finite().then_some(matrix)
                    })
                    .collect()
            })
            .collect()
    }
}

fn global(local: &[Mat4], parents: &[Option<usize>], mut id: usize) -> Option<Mat4> {
    let mut m = *local.get(id)?;
    for _ in 0..local.len() {
        let Some(parent) = parents[id] else {
            return Some(m);
        };
        id = parent;
        m = local[id] * m;
    }
    None
}

impl Model {
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        let word = |at: usize| {
            Some(u32::from_le_bytes(bytes.get(at..at.checked_add(4)?)?.try_into().ok()?) as usize)
        };
        if bytes.get(..4)? != b"glTF"
            || word(4)? != 2
            || word(8)? != bytes.len()
            || bytes.get(16..20)? != b"JSON"
        {
            return None;
        }
        let end = word(12)?.checked_add(20)?;
        let meta: Value = serde_json::from_slice(bytes.get(20..end)?).ok()?;
        let data = bytes.get(end.checked_add(8)?..)?;
        if bytes.get(end + 4..end + 8)? != b"BIN\0"
            || word(end)? != data.len()
            || meta["asset"]["version"] != "2.0"
        {
            return None;
        }
        let file = File { meta, data };
        let doc = &file.meta;
        let nodes = doc["nodes"].as_array()?;
        if nodes.len() > 1024 {
            return None;
        }
        let mut local = Vec::new();
        let mut parents = vec![None; nodes.len()];
        for (i, node) in nodes.iter().enumerate() {
            let m = if !node["matrix"].is_null() {
                Mat4::from_cols_array(&numbers(&node["matrix"], [0.; 16])?)
            } else {
                Mat4::from_scale_rotation_translation(
                    numbers(&node["scale"], [1.; 3])?.into(),
                    Quat::from_array(numbers(&node["rotation"], [0., 0., 0., 1.])?),
                    numbers(&node["translation"], [0.; 3])?.into(),
                )
            };
            if !m.is_finite() || m.determinant().abs() < 1e-10 {
                return None;
            }
            local.push(m);
            if let Some(children) = node["children"].as_array() {
                for c in children {
                    if parents.get_mut(index(c)?)?.replace(i).is_some() {
                        return None;
                    }
                }
            }
        }
        let poses = file.poses(nodes, &local, &parents)?;
        let mut vertices = vec![];
        let mut indices = vec![];
        let mut parts = vec![];
        for (id, mesh) in doc["meshes"].as_array()?.iter().enumerate() {
            let instances = nodes
                .iter()
                .enumerate()
                .filter(|(_, n)| index(&n["mesh"]) == Some(id))
                .map(|(i, _)| global(&local, &parents, i))
                .collect::<Option<Vec<_>>>()?;
            if instances.is_empty() {
                return None;
            }
            for p in mesh["primitives"].as_array()? {
                if index(&p["mode"]).unwrap_or(4) != 4 {
                    return None;
                }
                let mat = &doc["materials"].get(index(&p["material"])?)?["pbrMetallicRoughness"];
                let color = numbers(&mat["baseColorFactor"], [1.; 4])?;
                let rough = mat["roughnessFactor"].as_f64().unwrap_or(1.) as f32;
                let attrs = &p["attributes"];
                let pos = file.accessor::<3>(&attrs["POSITION"])?;
                let normals = file.accessor::<3>(&attrs["NORMAL"])?;
                let uv = file.accessor::<2>(&attrs["TEXCOORD_0"])?;
                let colors = file.accessor::<4>(&attrs["COLOR_0"])?;
                let (joints, weights) = if poses.len() > 1 {
                    (
                        file.accessor::<4>(&attrs["JOINTS_0"])?,
                        file.accessor::<4>(&attrs["WEIGHTS_0"])?,
                    )
                } else {
                    (vec![[0.; 4]; pos.len()], vec![[1., 0., 0., 0.]; pos.len()])
                };
                let base = vertices.len() as u32;
                for (i, xyz) in pos.iter().enumerate() {
                    let mut v = [0.; 24];
                    v[..3].copy_from_slice(xyz);
                    v[3] = 1.;
                    v[4..7].copy_from_slice(normals.get(i)?);
                    for j in 0..4 {
                        v[8 + j] = colors.get(i)?[j] * color[j];
                    }
                    v[12..14].copy_from_slice(uv.get(i)?);
                    v[14] = rough;
                    if joints
                        .get(i)?
                        .iter()
                        .any(|&j| j < 0. || j as usize >= poses[0].len())
                    {
                        return None;
                    }
                    v[16..20].copy_from_slice(&joints[i]);
                    v[20..].copy_from_slice(weights.get(i)?);
                    vertices.push(v);
                }
                let first = indices.len() as u32;
                for [idx] in file.accessor::<1>(&p["indices"])? {
                    if idx < 0. || idx as usize >= pos.len() {
                        return None;
                    }
                    indices.push(base + idx as u32);
                }
                if !indices.len().is_multiple_of(3) {
                    return None;
                }
                let mut lo = Vec3::splat(f32::INFINITY);
                let mut hi = -lo;
                for &xyz in &pos {
                    let point = Vec3::from_array(xyz);
                    lo = lo.min(point);
                    hi = hi.max(point);
                }
                parts.push(Part {
                    indices: first..indices.len() as u32,
                    instances: instances.clone(),
                    slot: mesh["name"]
                        .as_str()
                        .and_then(|n| n.strip_prefix("control-"))
                        .and_then(|v| v.parse().ok()),
                    center: (lo + hi) * 0.5,
                    radius: lo.distance(hi) * 0.5,
                    surface: match mesh["name"].as_str().unwrap_or_default().split('.').next() {
                        Some("tile") => 1,
                        Some("water") => 4,
                        Some("paving") => 5,
                        Some("neon" | "promenade" | "lamp") => 6,
                        Some("sky") => 7,
                        Some("ground") => 8,
                        Some(s) if s.starts_with("ground-") => 8,
                        Some(s) if s.starts_with("badge-") => 9,
                        _ => 0,
                    },
                });
            }
        }
        (!parts.is_empty()).then_some(Self {
            vertices,
            indices,
            parts,
            poses,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn blender_exports_have_valid_materials_topology_and_poses() {
        let mut count = 0;
        for item in std::fs::read_dir("../../../graphics-3d/assets/exported").unwrap() {
            let path = item.unwrap().path();
            if path.extension().is_none_or(|ext| ext != "glb") {
                continue;
            }
            let bytes = std::fs::read(&path).unwrap();
            let model =
                Model::parse(&bytes).unwrap_or_else(|| panic!("Invalid GLB {}", path.display()));
            assert!(Model::parse(&bytes[..bytes.len() - 1]).is_none());
            assert!(
                model
                    .vertices
                    .iter()
                    .all(|v| v[4..7].iter().map(|n| n * n).sum::<f32>() > 0.9
                        && (v[20..].iter().sum::<f32>() - 1.).abs() < 0.001)
            );
            if model.poses.len() > 1 {
                let id = path.file_stem().unwrap().to_string_lossy();
                let human = id.starts_with("skater")
                    || (id.starts_with(['m', 'w']) && id.as_bytes()[1].is_ascii_digit());
                assert_eq!(model.poses[0].len(), if human { 10 } else { 6 });
                assert_ne!(model.poses[0], model.poses[6]);
                assert_ne!(model.poses[6], model.poses[36]);
            }
            count += 1;
        }
        assert!(count >= 232);
    }
}

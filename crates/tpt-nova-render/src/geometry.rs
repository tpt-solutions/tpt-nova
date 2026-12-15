// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 TPT Solutions

//! Cube geometry shared by every backend. No GPU types live here.

/// One cube vertex: position, face normal and UV.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct Vertex {
    pub(crate) position: [f32; 3],
    #[cfg_attr(not(feature = "wgpu-backend"), allow(dead_code))]
    pub(crate) normal: [f32; 3],
    pub(crate) uv: [f32; 2],
}

/// One cube face: four corner positions plus a shared normal.
type CubeFace = ([f32; 3], [f32; 3], [f32; 3], [f32; 3], [f32; 3]);

pub(crate) fn build_cube() -> (Vec<Vertex>, Vec<u16>) {
    // 6 faces x 4 verts. Normals per face.
    let s = 0.5f32;
    let faces: [CubeFace; 6] = [
        // +X
        (
            [s, -s, -s],
            [s, s, -s],
            [s, s, s],
            [s, -s, s],
            [1.0, 0.0, 0.0],
        ),
        // -X
        (
            [-s, -s, s],
            [-s, s, s],
            [-s, s, -s],
            [-s, -s, -s],
            [-1.0, 0.0, 0.0],
        ),
        // +Y
        (
            [-s, s, -s],
            [-s, s, s],
            [s, s, s],
            [s, s, -s],
            [0.0, 1.0, 0.0],
        ),
        // -Y
        (
            [-s, -s, s],
            [-s, -s, -s],
            [s, -s, -s],
            [s, -s, s],
            [0.0, -1.0, 0.0],
        ),
        // +Z
        (
            [-s, -s, s],
            [s, -s, s],
            [s, s, s],
            [-s, s, s],
            [0.0, 0.0, 1.0],
        ),
        // -Z
        (
            [s, -s, -s],
            [-s, -s, -s],
            [-s, s, -s],
            [s, s, -s],
            [0.0, 0.0, -1.0],
        ),
    ];

    let mut vertices = Vec::new();
    let mut indices: Vec<u16> = Vec::new();
    // Per-face UVs (0,0) -> (1,1) so a neural albedo texture maps cleanly.
    let uvs: [[f32; 2]; 4] = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
    for (a, b, c, d, n) in faces.iter() {
        let base = vertices.len() as u16;
        for (p, uv) in [(*a, uvs[0]), (*b, uvs[1]), (*c, uvs[2]), (*d, uvs[3])] {
            vertices.push(Vertex {
                position: p,
                normal: *n,
                uv,
            });
        }
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    (vertices, indices)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cube_vertices_carry_in_range_uvs() {
        // The neural albedo pipeline samples the cube by UV, so every vertex
        // must carry a UV in [0,1] (regression guard for the added vertex attr).
        let (vertices, _) = build_cube();
        for (i, v) in vertices.iter().enumerate() {
            assert!(
                (0.0..=1.0).contains(&v.uv[0]) && (0.0..=1.0).contains(&v.uv[1]),
                "vertex {i} uv out of range: {:?}",
                v.uv
            );
        }
    }

    #[test]
    fn cube_has_correct_topology() {
        let (vertices, indices) = build_cube();
        // 6 faces * 4 verts, 6 faces * 2 tris * 3 indices.
        assert_eq!(vertices.len(), 24);
        assert_eq!(indices.len(), 36);
        // Every index must reference a real vertex.
        assert!(indices.iter().all(|&i| (i as usize) < vertices.len()));
        // Each face's four verts must share the same normal.
        for face in 0..6 {
            let n0 = vertices[face * 4].normal;
            for k in 1..4 {
                assert_eq!(
                    vertices[face * 4 + k].normal,
                    n0,
                    "face {face} normal mismatch"
                );
            }
        }
    }
}

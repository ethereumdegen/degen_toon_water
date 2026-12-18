use bevy::{prelude::*, render::storage::ShaderBuffer};

/// An oriented box in world space. Scale gives the **full** side lengths;
/// rotation orients the box, not the velocity. The shader fades its influence
/// at each face, including the top and bottom.
#[derive(Clone, Copy, Debug)]
pub struct WaterCurrent {
    pub transform: Transform,
    /// World-space (X, Z) velocity in units per second.
    pub velocity: Vec2,
}

impl WaterCurrent {
    pub fn new(transform: Transform, velocity: Vec2) -> Self {
        Self { transform, velocity }
    }
}

/// A shared GPU flow field. Clones reference the same buffer, including its
/// broad-phase bounds. Create separate fields for independently edited water.
#[derive(Clone, Debug)]
pub struct FlowField(pub(crate) Handle<ShaderBuffer>);

impl FlowField {
    /// Upload the currents once. Overlapping boxes blend in the shader.
    pub fn new(
        buffers: &mut Assets<ShaderBuffer>,
        currents: impl IntoIterator<Item = WaterCurrent>,
    ) -> Self {
        let mut buffer = ShaderBuffer::default();
        write_currents(&mut buffer, currents);
        Self(buffers.add(buffer))
    }

    /// No directional currents. The surface noise still animates.
    pub fn still(buffers: &mut Assets<ShaderBuffer>) -> Self {
        Self::new(buffers, [])
    }
}

pub(crate) fn write_currents(
    buffer: &mut ShaderBuffer,
    currents: impl IntoIterator<Item = WaterCurrent>,
) {
    let mut lo = Vec2::MAX;
    let mut hi = Vec2::MIN;
    // One XZ bounds header followed by the shader's four-vec4 Current records.
    // Write into Bevy's allocation directly; a previous upload may have taken it.
    buffer.clear();
    let records = currents.into_iter().flat_map(|current| {
        let transform = current.transform;
        let center = transform.translation;
        let half = transform.scale.abs() * 0.5;
        let rotation = transform.rotation;
        let extent = (Mat3::from_quat(rotation).abs() * half).xz();
        lo = lo.min(center.xz() - extent);
        hi = hi.max(center.xz() + extent);
        [
            center.extend(half.length_squared()),
            half.extend(0.0),
            Vec4::from_array(rotation.inverse().to_array()),
            current.velocity.extend(0.0).extend(0.0),
        ]
    });
    buffer.extend(std::iter::once(Vec4::ZERO).chain(records));
    if lo.x > hi.x {
        // Runtime-sized shader arrays require one element even when the inverted
        // bounds reject every fragment before the loop.
        buffer.extend_from_slice(&[Vec4::ZERO; 4]);
    }
    buffer.cast_slice_mut::<Vec4>().unwrap()[0] = Vec4::new(lo.x, lo.y, hi.x, hi.y);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build_toon_water_material;

    #[test]
    fn rotated_box_keeps_world_velocity_and_packs_world_to_local_rotation() {
        let transform = Transform::from_xyz(4.0, 2.0, -8.0)
            .with_scale(Vec3::new(-2.0, 4.0, 8.0))
            .with_rotation(Quat::from_rotation_y(std::f32::consts::FRAC_PI_2));
        let mut buffers = Assets::default();
        let field = FlowField::new(&mut buffers, [WaterCurrent::new(transform, Vec2::X)]);
        let rows = buffers.get(&field.0).unwrap().cast_slice::<Vec4>().unwrap();
        assert!(rows[0].abs_diff_eq(Vec4::new(0.0, -9.0, 8.0, -7.0), 1e-5));
        assert_eq!(rows[1], Vec4::new(4.0, 2.0, -8.0, 21.0));
        assert_eq!(rows[2], Vec4::new(1.0, 2.0, 4.0, 0.0));
        let local = Quat::from_array(rows[3].to_array()) * Vec3::X;
        assert!(local.abs_diff_eq(Vec3::Z, 1e-5));
        assert_eq!(rows[4], Vec4::X);
    }

    #[test]
    fn shared_buffer_tracks_union_then_rejects_everywhere_when_cleared() {
        let mut buffers = Assets::default();
        let field = FlowField::still(&mut buffers);
        let water = build_toon_water_material(field.clone());
        let left = WaterCurrent::new(Transform::from_xyz(-3.0, 0.0, 2.0), Vec2::X);
        let right = WaterCurrent::new(Transform::from_xyz(1.0, 0.0, -4.0), Vec2::Y);
        water.extension.update_flows(&mut buffers, [left, right]);
        let rows = buffers.get(&field.0).unwrap().cast_slice::<Vec4>().unwrap();
        assert_eq!(rows[0], Vec4::new(-3.5, -4.5, 1.5, 2.5));
        assert_eq!(rows[8], Vec4::Y);

        water.extension.update_flows(&mut buffers, []);
        let rows = buffers.get(&field.0).unwrap().cast_slice::<Vec4>().unwrap();
        assert!(rows[0].x > rows[0].z && rows[0].y > rows[0].w);
        assert_eq!(&rows[1..], &[Vec4::ZERO; 4]);
    }
}

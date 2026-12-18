//! Material creation and artist controls.

use crate::{
    DEFAULT_DISTORTION_MAP_HANDLE, DEFAULT_NOISE_MAP_HANDLE, FlowField, TOON_WATER_SHADER_HANDLE,
    WaterCurrent, flow::write_currents,
};
use bevy::{
    pbr::{ExtendedMaterial, MaterialExtension},
    prelude::*,
    reflect::TypePath,
    render::{
        render_resource::{AsBindGroup, ShaderType},
        storage::ShaderBuffer,
    },
    shader::ShaderRef,
};

pub type ToonWaterMaterial = ExtendedMaterial<StandardMaterial, ToonWaterMaterialBase>;

/// Build translucent, double-sided water using the embedded noise textures.
/// Pass [`FlowField::still`] for water without directional currents.
pub fn build_toon_water_material(flows: FlowField) -> ToonWaterMaterial {
    ExtendedMaterial {
        base: StandardMaterial {
            alpha_mode: AlphaMode::Blend,
            double_sided: true,
            cull_mode: None,
            unlit: true,
            ..default()
        },
        extension: ToonWaterMaterialBase {
            custom_uniforms: default(),
            flows: flows.0,
            surface_noise_texture: Some(DEFAULT_NOISE_MAP_HANDLE),
            surface_distortion_texture: Some(DEFAULT_DISTORTION_MAP_HANDLE),
        },
    }
}

/// Linear colors and surface controls. Set a preset before spawning the mesh;
/// the plugin derives `coord_offset` and `coord_scale` from its world transform.
#[derive(Clone, ShaderType, Debug)]
pub struct ToonWaterMaterialUniforms {
    pub depth_gradient_shallow: LinearRgba,
    pub depth_gradient_deep: LinearRgba,
    /// Positive vertical depth at which the deep color takes over.
    pub depth_max_distance: f32,
    /// Surface glints and river streaks, separate from shoreline foam.
    pub foam_color: LinearRgba,
    pub surface_noise_scroll: Vec2,
    /// Lower values produce more surface foam.
    pub surface_noise_cutoff: f32,
    pub surface_distortion_amount: f32,
    /// Surface foam bias at steep intersections.
    pub foam_max_distance: f32,
    /// Surface foam bias on flat water.
    pub foam_min_distance: f32,
    pub noise_map_scale: f32,
    pub coord_offset: Vec2,
    pub coord_scale: Vec2,
    /// Directional shadow influence, from 0 (off) to 1 (full).
    pub directional_shadow_strength: f32,
    /// Vertical depth in world units at which shoreline froth fades out. Zero disables it.
    pub shoreline_width: f32,
    /// Shoreline tint and peak opacity. Zero alpha disables just the contact froth.
    pub shoreline_foam: LinearRgba,
}

impl Default for ToonWaterMaterialUniforms {
    fn default() -> Self {
        Self {
            depth_gradient_shallow: LinearRgba::new(0.325, 0.807, 0.971, 0.725),
            depth_gradient_deep: LinearRgba::new(0.086, 0.307, 0.7, 0.949),
            depth_max_distance: 2.0,
            foam_color: LinearRgba::new(0.9, 0.9, 0.9, 1.0),
            surface_noise_scroll: Vec2::splat(0.03),
            surface_noise_cutoff: 0.9,
            surface_distortion_amount: 0.14,
            foam_max_distance: 0.6,
            foam_min_distance: 0.14,
            noise_map_scale: 2.0,
            coord_offset: Vec2::ZERO,
            coord_scale: Vec2::ONE,
            directional_shadow_strength: 0.0,
            shoreline_width: 0.30,
            shoreline_foam: LinearRgba::new(1.0, 1.0, 1.0, 0.42),
        }
    }
}

impl ToonWaterMaterialUniforms {
    /// Clear turquoise shallows with a long depth gradient and sparse glints.
    pub fn lagoon() -> Self {
        Self {
            depth_gradient_shallow: LinearRgba::new(0.18, 0.88, 0.76, 0.46),
            depth_gradient_deep: LinearRgba::new(0.015, 0.32, 0.48, 0.93),
            depth_max_distance: 4.0,
            surface_noise_scroll: Vec2::new(0.009, 0.005),
            surface_noise_cutoff: 1.05,
            shoreline_width: 0.18,
            ..default()
        }
    }

    /// Blue-green river with a broad foamy edge and directional shadows.
    pub fn river() -> Self {
        Self {
            depth_gradient_shallow: LinearRgba::new(0.19, 0.67, 0.65, 0.61),
            depth_gradient_deep: LinearRgba::new(0.025, 0.16, 0.29, 0.96),
            depth_max_distance: 1.6,
            surface_noise_scroll: Vec2::new(0.016, 0.009),
            directional_shadow_strength: 0.56,
            shoreline_width: 0.42,
            shoreline_foam: LinearRgba::new(0.92, 1.0, 1.0, 0.64),
            ..default()
        }
    }
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct ToonWaterMaterialBase {
    #[uniform(100)]
    pub custom_uniforms: ToonWaterMaterialUniforms,
    #[texture(101)]
    #[sampler(102)]
    pub surface_noise_texture: Option<Handle<Image>>,
    #[texture(103)]
    #[sampler(104)]
    pub surface_distortion_texture: Option<Handle<Image>>,
    #[storage(105, read_only)]
    flows: Handle<ShaderBuffer>,
}

impl ToonWaterMaterialBase {
    /// Replace all currents in this field, keeping its handle. Changes apply to
    /// every material sharing the field. Pass `[]` for still water.
    ///
    /// Panics if the field was removed from `buffers` while still in use.
    pub fn update_flows(
        &self,
        buffers: &mut Assets<ShaderBuffer>,
        currents: impl IntoIterator<Item = WaterCurrent>,
    ) {
        let mut buffer = buffers
            .get_mut(&self.flows)
            .expect("missing water flow field");
        write_currents(&mut buffer, currents);
    }
}

impl MaterialExtension for ToonWaterMaterialBase {
    fn fragment_shader() -> ShaderRef {
        ShaderRef::Handle(TOON_WATER_SHADER_HANDLE)
    }
}

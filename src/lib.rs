//! Stylized Bevy water with depth-based color, shoreline froth and local currents.
//! Register [`DegenToonWaterPlugin`] after Bevy's default plugins, then create a
//! material with [`build_toon_water_material`] and a [`FlowField`]. Use a camera
//! with `DepthPrepass` and `NormalPrepass` for shoreline and obstacle effects.

use bevy::{
    asset::{RenderAssetUsages, uuid_handle},
    image::{CompressedImageFormats, ImageSampler, ImageType},
    prelude::*,
};

pub mod camera;
mod flow;
pub mod toonwater_material;

pub use flow::{FlowField, WaterCurrent};
pub use toonwater_material::{
    ToonWaterMaterial, ToonWaterMaterialUniforms, WaterLighting, WaterQuality,
    build_toon_water_material,
};

pub(crate) const TOON_WATER_SHADER_HANDLE: Handle<Shader> =
    uuid_handle!("00000000-0000-0000-3dac-2d7e2704e047");
const OCEAN_SHADER_HANDLE: Handle<Shader> = uuid_handle!("cc2caa4c-308a-47f3-9527-9f6290d87674");
pub const DEFAULT_NOISE_MAP_HANDLE: Handle<Image> =
    uuid_handle!("00000000-0000-0000-556a-1ec09a4a39ad");
pub const DEFAULT_DISTORTION_MAP_HANDLE: Handle<Image> =
    uuid_handle!("00000000-0000-0000-5965-bfbb54d51d26");

/// Registers the material, shader and embedded linear noise textures.
pub struct DegenToonWaterPlugin;

impl Plugin for DegenToonWaterPlugin {
    fn build(&self, app: &mut App) {
        // Use stable WESL module names so High can import the same flow field
        // and surface bindings from Low even in a versioned Cargo directory.
        let mut shaders = app.world_mut().resource_mut::<Assets<Shader>>();
        for (handle, source, path) in [
            (
                TOON_WATER_SHADER_HANDLE,
                include_str!("assets/toonwater.wesl"),
                "embedded://degen_toon_water/shaders/toonwater.wesl",
            ),
            (
                OCEAN_SHADER_HANDLE,
                include_str!("assets/ocean.wesl"),
                "embedded://degen_toon_water/shaders/ocean.wesl",
            ),
        ] {
            shaders
                .insert(handle.id(), Shader::from_wesl(source, path))
                .expect("valid embedded shader handle");
        }

        let mut images = app.world_mut().resource_mut::<Assets<Image>>();
        for (handle, bytes) in [
            (
                DEFAULT_NOISE_MAP_HANDLE,
                include_bytes!("assets/PerlinNoise.png").as_slice(),
            ),
            (
                DEFAULT_DISTORTION_MAP_HANDLE,
                include_bytes!("assets/WaterDistortion.png").as_slice(),
            ),
        ] {
            let image = Image::from_buffer(
                bytes,
                ImageType::Format(ImageFormat::Png),
                CompressedImageFormats::empty(),
                false,
                ImageSampler::default(),
                RenderAssetUsages::default(),
            )
            .expect("embedded water texture must be a valid PNG");
            images
                .insert(&handle, image)
                .expect("valid embedded texture handle");
        }

        app.add_plugins(MaterialPlugin::<ToonWaterMaterial>::default())
            .add_systems(
                PostUpdate,
                update_material_coord_scale.after(TransformSystems::Propagate),
            );
    }
}

fn update_material_coord_scale(
    surfaces: Query<
        (&MeshMaterial3d<ToonWaterMaterial>, &GlobalTransform),
        Or<(
            Changed<GlobalTransform>,
            Changed<MeshMaterial3d<ToonWaterMaterial>>,
        )>,
    >,
    mut materials: ResMut<Assets<ToonWaterMaterial>>,
) {
    for (handle, transform) in &surfaces {
        if let Some(mut material) = materials.get_mut(handle) {
            let uniforms = &mut material.extension.custom_uniforms;
            uniforms.coord_offset = transform.translation().xz();
            uniforms.coord_scale = transform.to_scale_rotation_translation().0.xz();
        }
    }
}

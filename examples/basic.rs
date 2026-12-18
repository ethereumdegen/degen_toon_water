//! Q: water quality. Space: currents. F: shoreline foam. Drag to look; W/S to fly.

use bevy::{
    core_pipeline::prepass::{DepthPrepass, NormalPrepass},
    light::NotShadowCaster,
    prelude::*,
    render::storage::ShaderBuffer,
};
use degen_toon_water::{
    DegenToonWaterPlugin, FlowField, ToonWaterMaterial, ToonWaterMaterialUniforms, WaterCurrent,
    WaterQuality, build_toon_water_material, camera,
};

fn main() {
    App::new()
        .add_plugins((DefaultPlugins, DegenToonWaterPlugin))
        .add_systems(Startup, setup)
        .add_systems(
            Update,
            (
                toggle_water,
                camera::update_camera_look,
                camera::update_camera_move,
            ),
        )
        .run();
}

fn currents() -> [WaterCurrent; 2] {
    // The reaches overlap around the central rocks. World XZ velocity is
    // independent of the orientation of each volume.
    [-1.0, 1.0].map(|side| {
        WaterCurrent::new(
            Transform::from_xyz(0.0, 0.0, side * 6.0)
                .with_rotation(Quat::from_rotation_y(side * 0.18))
                .with_scale(Vec3::new(10.0, 2.0, 19.0)),
            Vec2::new(side * 0.6, 3.4),
        )
    })
}

fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut water_materials: ResMut<Assets<ToonWaterMaterial>>,
    mut buffers: ResMut<Assets<ShaderBuffer>>,
) {
    let mut river = build_toon_water_material(FlowField::new(&mut buffers, currents()));
    river.extension.custom_uniforms = ToonWaterMaterialUniforms::river();
    commands.spawn((
        Mesh3d(meshes.add(Plane3d::default().mesh().size(1.0, 1.0))),
        MeshMaterial3d(water_materials.add(river)),
        Transform::from_scale(Vec3::new(24.0, 1.0, 80.0)),
        NotShadowCaster,
    ));

    // Opaque geometry provides the depth gradient and shoreline contacts.
    commands.spawn((
        Mesh3d(meshes.add(Cuboid::new(24.0, 1.0, 80.0))),
        MeshMaterial3d(materials.add(Color::srgb(0.35, 0.35, 0.23))),
        Transform::from_xyz(0.0, -2.3, 0.0),
    ));
    let bank = meshes.add(Cuboid::new(26.0, 2.0, 80.0));
    let sand = materials.add(Color::srgb(0.86, 0.68, 0.44));
    for side in [-1.0, 1.0] {
        commands.spawn((
            Mesh3d(bank.clone()),
            MeshMaterial3d(sand.clone()),
            Transform::from_xyz(side * 16.5, 0.9, 0.0)
                .with_rotation(Quat::from_rotation_z(side * 0.18)),
        ));
    }

    let rock = meshes.add(Sphere::new(1.0).mesh().ico(1).unwrap());
    let stone = materials.add(Color::srgb(0.40, 0.39, 0.43));
    for (x, y, z, scale) in [
        (-3.6, -0.1, -3.0, Vec3::new(1.8, 1.2, 1.3)),
        (-2.2, -0.1, -2.0, Vec3::new(0.6, 0.5, 0.6)),
        (0.4, -0.3, 0.2, Vec3::new(1.1, 1.3, 0.9)),
        (1.6, -0.2, 0.4, Vec3::new(0.5, 0.6, 0.6)),
        (4.6, -0.3, 3.6, Vec3::new(1.4, 0.9, 1.2)),
        (-1.4, -0.9, 3.5, Vec3::new(1.3, 0.8, 1.1)),
    ] {
        commands.spawn((
            Mesh3d(rock.clone()),
            MeshMaterial3d(stone.clone()),
            Transform::from_xyz(x, y, z).with_scale(scale),
        ));
    }

    commands.spawn((
        DirectionalLight {
            shadow_maps_enabled: true,
            illuminance: light_consts::lux::OVERCAST_DAY,
            ..default()
        },
        Transform::from_xyz(-6.0, 7.0, 3.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));
    commands.spawn((
        Camera3d::default(),
        DepthPrepass,
        NormalPrepass,
        Transform::from_xyz(3.2, 6.4, 10.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));
}

fn toggle_water(
    keys: Res<ButtonInput<KeyCode>>,
    surface: Single<&MeshMaterial3d<ToonWaterMaterial>>,
    mut materials: ResMut<Assets<ToonWaterMaterial>>,
    mut buffers: ResMut<Assets<ShaderBuffer>>,
    mut still: Local<bool>,
) {
    if keys.just_pressed(KeyCode::KeyQ) {
        let mut material = materials.get_mut(*surface).unwrap();
        material.extension.quality = match material.extension.quality {
            WaterQuality::Low => WaterQuality::High,
            WaterQuality::High => WaterQuality::Low,
        };
    }
    if keys.just_pressed(KeyCode::Space) {
        *still = !*still;
        let river = &materials.get(*surface).unwrap().extension;
        if *still {
            river.update_flows(&mut buffers, []);
        } else {
            river.update_flows(&mut buffers, currents());
        }
    }
    if keys.just_pressed(KeyCode::KeyF) {
        let mut material = materials.get_mut(*surface).unwrap();
        let width = &mut material.extension.custom_uniforms.shoreline_width;
        *width = if *width > 0.0 {
            0.0
        } else {
            ToonWaterMaterialUniforms::river().shoreline_width
        };
    }
}

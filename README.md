# Degen Toon Water

A Bevy 0.20 material for horizontal water surfaces. Opaque geometry under the surface drives the depth gradient, the foam around obstacles and a moving fringe at the shore. Oriented volumes add directional currents. The shader and both noise textures are embedded; no asset folder is required.

## Try it

From the repository, run `cargo run --example basic`. **Space** switches the river between flowing and still, **F** toggles the shoreline fringe, and **W/S** fly forward and backward. Drag with the left mouse button to look around.

## Add water to a scene

```toml
[dependencies]
bevy = "0.20.1"
degen_toon_water = "0.21.0"
```

Register `DegenToonWaterPlugin` after `DefaultPlugins`. Add `DepthPrepass` and `NormalPrepass` to the viewing camera. Here is a minimal setup with a sloping, opaque lake bed:

```rust
use bevy::{
    core_pipeline::prepass::{DepthPrepass, NormalPrepass},
    light::NotShadowCaster,
    prelude::*,
    render::storage::ShaderBuffer,
};
use degen_toon_water::{
    DegenToonWaterPlugin, FlowField, ToonWaterMaterial, ToonWaterMaterialUniforms,
    build_toon_water_material,
};

fn main() {
    App::new()
        .add_plugins((DefaultPlugins, DegenToonWaterPlugin))
        .add_systems(Startup, setup)
        .run();
}

fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut water: ResMut<Assets<ToonWaterMaterial>>,
    mut buffers: ResMut<Assets<ShaderBuffer>>,
) {
    let mut lake = build_toon_water_material(FlowField::still(&mut buffers));
    lake.extension.custom_uniforms = ToonWaterMaterialUniforms::lagoon();
    commands.spawn((
        Mesh3d(meshes.add(Plane3d::default().mesh().size(1.0, 1.0))),
        MeshMaterial3d(water.add(lake)),
        Transform::from_scale(Vec3::new(24.0, 1.0, 24.0)),
        NotShadowCaster,
    ));
    commands.spawn((
        Mesh3d(meshes.add(Cuboid::new(30.0, 1.0, 30.0))),
        MeshMaterial3d(materials.add(Color::srgb(0.78, 0.66, 0.44))),
        Transform::from_xyz(0.0, -1.4, 0.0).with_rotation(Quat::from_rotation_z(0.22)),
    ));
    commands.spawn((
        DirectionalLight::default(),
        Transform::from_xyz(-4.0, 8.0, 3.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));
    commands.spawn((
        Camera3d::default(), DepthPrepass, NormalPrepass,
        Transform::from_xyz(0.0, 6.0, 9.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));
}
```

Scale a unit plane using `Transform` so the plugin can match the noise to its size and position. Use a distinct material asset per differently transformed surface. Without the depth prepass the water uses its deep color and has no contact fringe. The normal prepass adds extra foam against steep surfaces. A renderer with fragment storage buffers is required (not WebGL2).

## Water quality

Press **Q** in the example to switch quality. `WaterQuality::Low` is the original shader and the default. `High` adds moving wave normals and directional light trails, with smaller ripples and a clearer bed inside currents. Both use the same water level, depth palette and flow volumes. Switch on an existing material without rebuilding the mesh:

```rust
use degen_toon_water::{WaterLighting, WaterQuality};

lake.extension.quality = WaterQuality::High;
lake.extension.lighting = WaterLighting {
    sky: Vec3::new(0.86, 0.25, 0.105),
    sun: Vec3::NEG_X,
    sun_glint: Vec3::new(12.0, 6.9, 2.1),
    ..default()
};
```

Set `sun` and `moon` to unit world-space directions **toward** the lights. The glints follow those directions as the camera turns. Animate `sky`, `sun_glint` and `moon_glint` in linear RGB alongside your sky. Black disables a trail. High uses the depth prepass for transparency and shore contacts; Low also supports normal-prepass obstacle foam.

## Currents

Instead of `FlowField::still`, pass an array or iterator of `WaterCurrent` values. The transform describes a box in **world space**, including its full side lengths and rotation. The box must cross the water surface. Velocity is in **world XZ units per second**; rotating the box does not rotate the velocity.

```rust
use degen_toon_water::WaterCurrent;

let reach = WaterCurrent::new(
    Transform::from_xyz(0.0, 0.0, 2.0)
        .with_scale(Vec3::new(4.0, 2.0, 12.0))
        .with_rotation(Quat::from_rotation_y(0.3)),
    Vec2::new(0.8, 2.5),
);
let field = FlowField::new(&mut buffers, [reach]);
let river = build_toon_water_material(field);

// Only update when the volumes change; no new material or handle is needed.
let faster = WaterCurrent::new(reach.transform, reach.velocity * 1.5);
river.extension.update_flows(&mut buffers, [faster]);
river.extension.update_flows(&mut buffers, []); // back to still water
```

Overlapping currents blend at the edges. The plugin computes bounds and uploads the boxes together. Cloning a `FlowField` shares updates across materials. Create separate fields for independent changes. Currents affect rendering only, not physics. Still water retains animated surface noise.

## Art direction

Choose `ToonWaterMaterialUniforms::default()` for bright blue water, `::lagoon()` for clear shallows or `::river()` for darker water with shadows. Set the preset before spawning, then edit `material.extension.custom_uniforms`:

- `depth_gradient_shallow` and `depth_gradient_deep` are linear RGBA. `depth_max_distance` is the positive vertical depth at which the deep color takes over.
- `shoreline_width` controls how deep the contact fringe reaches, not its horizontal width. The default fades from 0.06 to 0.30 world units. Set it to `0.0` to disable the fringe without changing river streaks or surface foam.
- `shoreline_foam` sets the fringe tint and peak opacity (default white, alpha `0.42`). `foam_color` controls glints and river streaks separately. Lower `surface_noise_cutoff` for more surface foam.
- `directional_shadow_strength` ranges from `0.0` (default, off) to `1.0`. Enable `shadow_maps_enabled` on the directional light and keep `NotShadowCaster` on the water mesh.

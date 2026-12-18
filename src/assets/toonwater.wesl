import bevy_render::maths::quat_rotate;
import bevy_pbr::render::{
    forward_io::VertexOutput,
    mesh_view_bindings::{globals, lights, view},
    mesh_view_types::DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT,
    shadows::fetch_directional_shadow,
};
@if(DEPTH_PREPASS)
import bevy_pbr::{
    prepass::utils::prepass_depth,
    render::view_transformations::{position_ndc_to_view, position_view_to_world},
};
@if(DEPTH_PREPASS && NORMAL_PREPASS)
import bevy_pbr::prepass::utils::prepass_normal;

struct ToonWaterMaterialUniforms {
    depth_gradient_shallow: vec4<f32>,
    depth_gradient_deep: vec4<f32>,
    depth_max_distance: f32,
    foam_color: vec4<f32>,
    surface_noise_scroll: vec2<f32>,
    surface_noise_cutoff: f32,
    surface_distortion_amount: f32,
    foam_max_distance: f32,
    foam_min_distance: f32,
    noise_map_scale: f32,
    coord_offset: vec2<f32>,
    coord_scale: vec2<f32>,
    directional_shadow_strength: f32,
    shoreline_width: f32,
    shoreline_foam: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> water: ToonWaterMaterialUniforms;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var surface_noise_texture: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var surface_noise_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var surface_distortion_texture: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(104) var surface_distortion_sampler: sampler;

struct Current {
    center_radius_squared: vec4<f32>,
    half_extent: vec4<f32>,
    inverse_rotation: vec4<f32>,
    velocity: vec4<f32>,
}
struct FlowField {
    bounds: vec4<f32>,
    currents: array<Current>,
}
@group(constants::MATERIAL_BIND_GROUP) @binding(105) var<storage, read> field: FlowField;

// Project each reach into downstream/across-stream metres. Cross-fade the
// moving patterns, not their UVs: a bend must never stretch with elapsed time.
fn river_pattern(p: vec2<f32>, velocity: vec2<f32>) -> vec2<f32> {
    let speed = length(velocity);
    let axis = velocity / max(speed, 0.001);
    let travel = dot(p, axis) - globals.time * speed;
    let across = dot(p, vec2(-axis.y, axis.x));
    let bend = textureSampleLevel(surface_distortion_texture, surface_distortion_sampler,
        fract(vec2(travel * 0.012, across * 0.043)), 0.0).g - 0.5;
    let uv = vec2(travel * 0.016, (across + bend * 0.38) * 0.14);
    let crest = textureSampleLevel(surface_noise_texture, surface_noise_sampler, fract(uv), 0.0).r;
    let rapid = smoothstep(0.4, 3.5, speed);
    let ripple = smoothstep(0.60, 0.66, crest);
    let white = smoothstep(0.71 - 0.055 * rapid, 0.76 - 0.055 * rapid, crest);
    return vec2(ripple, 0.06 * ripple + (0.22 + 0.28 * rapid) * white);
}

fn flow_at(pos: vec3<f32>) -> vec3<f32> {
    if any(pos.xz < field.bounds.xy) || any(pos.xz > field.bounds.zw) {
        return vec3(0.0);
    }
    var pattern = vec2(0.0);
    var weight = 0.0;
    for (var i = 0u; i < arrayLength(&field.currents); i++) {
        let bound = field.currents[i].center_radius_squared;
        let offset = pos - bound.xyz;
        if dot(offset, offset) > bound.w {
            continue;
        }
        let local = abs(quat_rotate(field.currents[i].inverse_rotation, offset));
        let half_size = field.currents[i].half_extent.xyz;
        let gap = half_size - local;
        if any(gap <= vec3(0.0)) {
            continue;
        }
        let fade = smoothstep(vec3(0.0), half_size * vec3(0.42, 0.22, 0.44), gap);
        let velocity = field.currents[i].velocity.xy;
        let w = fade.x * fade.y * fade.z * smoothstep(0.0, 0.45, length(velocity));
        pattern += river_pattern(offset.xz, velocity) * w;
        weight += w;
    }
    return vec3(pattern / max(weight, 0.0001), saturate(weight));
}

// Rotate the sun around the camera's forward axis to sweep highlights across the water.
fn calculate_sun_band(world_position: vec3<f32>) -> f32 {
    let view_direction = normalize(world_position - view.world_position);
    let basis = transpose(view.world_from_view);
    let camera_forward = -normalize(basis[2].xyz);
    let camera_right = normalize(basis[0].xyz);
    let camera_up = normalize(basis[1].xyz);
    let angle = globals.time * 0.1;
    let sun_direction = normalize(
        camera_forward + camera_right * cos(angle) * 0.3 + camera_up * sin(angle) * 0.3
    );
    let reflection = reflect(view_direction, vec3(0.0, 1.0, 0.0));
    let alignment = dot(reflection, sun_direction) * 0.5 + 0.5;
    let bands = sin(alignment * 2.0 * 3.14159) * 0.5 + 0.5;
    return pow(bands, 5.0);
}

fn water_sun(mesh: VertexOutput) -> f32 {
    if water.directional_shadow_strength == 0.0 {
        return 1.0;
    }
    let view_z = (view.view_from_world * mesh.world_position).z;
    var sun = 1.0;
    for (var i = 0u; i < lights.n_directional_lights; i++) {
        let flags = lights.directional_lights[i].flags;
        if (flags & DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT) != 0u {
            sun = min(sun, fetch_directional_shadow(i, mesh.world_position, mesh.world_normal,
                view_z, mesh.position.xy));
        }
    }
    return mix(1.0, sun, water.directional_shadow_strength);
}

@fragment
fn fragment(mesh: VertexOutput) -> @location(0) vec4<f32> {
    // Only opaque surfaces close to the water contribute to the shallow gradient.
    var shallowness = 0.0;
    var coverage = 1.0;
    var contact = 0.0;
    @if(DEPTH_PREPASS) {
        let depth = prepass_depth(mesh.position, 0u);
        if depth > 0.0 {
            // Fragment positions already address pixel centers. Reconstruct the
            // bottom on the same ray, especially at grazing angles.
            let screen_uv = (mesh.position.xy - view.viewport.xy) / view.viewport.zw;
            let ndc = vec3(screen_uv.x * 2.0 - 1.0, 1.0 - screen_uv.y * 2.0, depth);
            let bottom = position_view_to_world(position_ndc_to_view(ndc));
            let thickness = mesh.world_position.y - bottom.y;
            shallowness = saturate(1.0 - thickness / water.depth_max_distance);
            // Sea-level flats can win or lose the depth test from pixel to pixel.
            // Fade the entire surface, including foam, but keep its underside.
            if view.world_position.y > mesh.world_position.y {
                coverage = smoothstep(0.005, 0.10, thickness);
                if water.shoreline_width > 0.0 {
                    contact = 1.0 - smoothstep(0.2 * water.shoreline_width, water.shoreline_width, thickness);
                }
            }
        }
    }
    let water_color = mix(water.depth_gradient_shallow, water.depth_gradient_deep, 1.0 - shallowness);

    // Steep intersections (e.g. logs) collect more foam than gently sloping shores.
    var foam_factor = 0.0;
    @if(DEPTH_PREPASS && NORMAL_PREPASS) {
        let normal = prepass_normal(mesh.position, 0u);
        foam_factor = (1.0 - saturate(dot(normal, normalize(mesh.world_normal)))) * shallowness;
    }
    let foam_amount = mix(water.foam_min_distance, water.foam_max_distance, foam_factor);
    let cutoff = water.surface_noise_cutoff - water.surface_noise_cutoff * foam_amount;

    let coord = water.coord_offset + mesh.uv * water.coord_scale;
    let scaled_uv = coord * water.noise_map_scale * 0.02;
    let distortion = textureSample(surface_distortion_texture, surface_distortion_sampler, scaled_uv);
    let distorted_uv = scaled_uv + distortion.rg * water.surface_distortion_amount;
    // Slightly different scroll speeds keep the foam pattern changing.
    let noise_uv = (distorted_uv + globals.time * water.surface_noise_scroll) % vec2(1.0);
    let alt_uv = (distorted_uv + globals.time * 1.1 * water.surface_noise_scroll) % vec2(1.0);
    let noise = textureSample(surface_noise_texture, surface_noise_sampler, noise_uv).r;
    let alt_noise = textureSample(surface_distortion_texture, surface_distortion_sampler, alt_uv).g;
    let surface_noise = smoothstep(cutoff - 0.01, cutoff + 0.01, noise * alt_noise * 2.0);

    let cloud_offset = abs(mesh.world_position.xz + vec2(globals.time, 0.0)) * 0.01;
    let cloud_uv = (cloud_offset + vec2((globals.time * 0.01) % 1.0)) % vec2(1.0);
    let cloud_sample = textureSample(surface_distortion_texture, surface_distortion_sampler, cloud_uv).r;
    let cloud_light = mix(0.5, 1.0, cloud_sample);
    let sun_band = calculate_sun_band(mesh.world_position.xyz);
    var foam_alpha = water.foam_color.a * (surface_noise * cloud_light * (sun_band + 0.05));
    var base = water_color.rgb;
    let flow = flow_at(mesh.world_position.xyz);
    base *= 1.0 + flow.z * (flow.x * 0.13 - 0.03);
    foam_alpha = mix(foam_alpha, saturate(water.foam_color.a * flow.y + 0.22 * foam_alpha), flow.z);
    let color = water.foam_color.rgb * foam_alpha + base * (1.0 - foam_alpha);
    let alpha = foam_alpha + water_color.a * (1.0 - foam_alpha);
    // Contact froth has its own tint and peak opacity, independent of sun
    // glints and river streaks. Keep a faint continuous edge between peaks.
    let froth = smoothstep(0.52, 0.68, noise + 0.15 * contact);
    let rim = contact * saturate(water.shoreline_foam.a) * mix(0.08 / 0.42, 1.0, froth);
    return vec4(mix(color, water.shoreline_foam.rgb, rim) * cloud_light * water_sun(mesh),
        mix(alpha, 1.0, rim) * coverage);
}

import bevy_pbr::render::{forward_io::VertexOutput, mesh_view_bindings::{globals, view}};
@if(DEPTH_PREPASS)
import bevy_pbr::{
    prepass::utils::prepass_depth,
    render::view_transformations::{position_ndc_to_view, position_view_to_world},
};
import super::toonwater::{
    water, flow_at, water_sun, surface_noise_texture, surface_noise_sampler,
    surface_distortion_texture, surface_distortion_sampler,
};

struct OceanLight {
    sky: vec3<f32>,
    sun: vec3<f32>,
    moon: vec3<f32>,
    sun_glint: vec3<f32>,
    moon_glint: vec3<f32>,
}
@group(constants::MATERIAL_BIND_GROUP) @binding(106) var<uniform> light: OceanLight;

fn chop(uv: vec2<f32>) -> vec2<f32> {
    return textureSampleLevel(surface_distortion_texture, surface_distortion_sampler, fract(uv), 0.0).rg - 0.5;
}

// Slopes of travelling swells in metres. Independent crosswind ripples break up
// the ridges; remove frequencies smaller than a pixel towards the horizon.
fn wind_slope(p: vec2<f32>, pixel: f32) -> vec2<f32> {
    let t = globals.time;
    let roll = p * vec2(0.016, 0.009) - vec2(0.017, 0.004) * t;
    let wind = chop(roll);
    let q = p + wind * 0.84;
    let phase = vec3(dot(q, vec2(1.34, 0.52)), dot(q, vec2(2.65, -0.83)), dot(q, vec2(1.7, 3.9)))
        - t * vec3(1.64, 2.23, 2.77);
    let waves = cos(phase) * (1.0 - smoothstep(vec3(0.45, 0.24, 0.16), vec3(1.8, 1.0, 0.65), vec3(pixel)));
    let swell = vec2(0.092, 0.036) * waves.x + vec2(0.06, -0.019) * waves.y + vec2(0.017, 0.039) * waves.z;
    let crosswind = chop(vec2(q.x - 0.37 * q.y, 0.37 * q.x + q.y) * vec2(0.14, 0.064) - t * vec2(0.044, -0.012));
    let riffles = chop(q.yx * vec2(0.22, 0.39) + t * vec2(0.032, -0.071));
    let capillary = chop((p + crosswind * 0.18) * vec2(0.91, 0.54) - t * vec2(0.123, 0.035));
    return swell + wind * (1.0 - smoothstep(0.25, 1.3, pixel))
        + crosswind * (1.33 * (1.0 - smoothstep(0.045, 0.28, pixel)))
        + riffles * (0.89 * (1.0 - smoothstep(0.016, 0.105, pixel)))
        + capillary * (0.53 * (1.0 - smoothstep(0.008, 0.046, pixel)));
}

// The trail is anchored to the celestial body's azimuth, not the camera.
// Individual wave facets light up only where they reflect it into this ray.
fn glitter(ray: vec3<f32>, reflected: vec3<f32>, source: vec3<f32>, tint: vec3<f32>, pixel: f32) -> vec3<f32> {
    let axis = source.xz / max(0.001, length(source.xz));
    let facing = dot(ray.xz, axis) / max(0.001, length(ray.xz));
    if facing < 0.86 || !any(tint > vec3(0.0)) { return vec3(0.0); }
    let across = dot(reflected.xz, vec2(-axis.y, axis.x));
    let along = reflected.y - max(0.095 - 0.29 * ray.y, source.y * 0.86);
    let spread = smoothstep(0.035, 0.46, pixel);
    let error = across * across * 560.0 + along * along * 420.0;
    let core = exp2(-error / (1.0 + 4.0 * spread));
    let sheen = 0.022 * exp2(-error * 0.03);
    let gate = smoothstep(0.86, 0.985, facing) * smoothstep(-0.24, 0.0, source.y);
    return tint * gate * (core * (1.0 - 0.985 * spread) + sheen);
}

@fragment
fn fragment(mesh: VertexOutput) -> @location(0) vec4<f32> {
    let pos = mesh.world_position.xyz;
    let p = pos.xz;
    let pixel = max(length(dpdx(p)), length(dpdy(p)));
    let ray = normalize(pos - view.world_position);
    var depth = water.depth_max_distance;
    @if(DEPTH_PREPASS) {
        let z = prepass_depth(mesh.position, 0u);
        if z > 0.0 {
            let uv = (mesh.position.xy - view.viewport.xy) / view.viewport.zw;
            let ndc = vec3(uv * vec2(2.0, -2.0) + vec2(-1.0, 1.0), z);
            depth = pos.y - position_view_to_world(position_ndc_to_view(ndc)).y;
        }
    }
    let above = ray.y < 0.0;
    let coverage = select(1.0, smoothstep(0.005, 0.10, depth), above);
    let deep = saturate(depth / water.depth_max_distance);
    let palette = mix(water.depth_gradient_shallow, water.depth_gradient_deep, deep);
    let flow = flow_at(pos);
    // Clear running water picks up less of the biome dye. Reveal the bed in
    // the shallows; keep the channel deeper blue and the foam on the surface.
    let channel = smoothstep(0.0, 0.68, flow.z);
    let luminance = dot(palette.rgb, vec3(0.213, 0.715, 0.072));
    let clear = luminance * vec3(0.69, 0.89, 1.18);
    let opacity = palette.a * mix(0.27, 0.61, deep);
    let base = mix(palette, vec4(clear, opacity), channel);
    var color = base;
    if above {
        // Keep the current's downstream streaks on top of shorter, sheltered waves.
        let wind = wind_slope(p, pixel);
        let strength = mix(1.0, 0.54 + 0.18 * flow.x, flow.z);
        let slope = wind * strength * mix(0.42, 1.0, smoothstep(0.0, 1.1, depth));
        let n = normalize(vec3(-slope.x, 1.0, -slope.y));
        let reflected = reflect(ray, n);
        let fresnel = pow(1.0 - saturate(-dot(ray, n)), 4.0);
        let crest = smoothstep(-0.19, 0.19, dot(slope, vec2(0.84, 0.54)));
        let horizon = light.sky * (0.31 + 0.47 * smoothstep(0.32, 1.8, pixel));
        let sky = mix(horizon, water.foam_color.rgb * vec3(0.14, 0.26, 0.42), smoothstep(0.0, 0.48, reflected.y));
        let body = mix(base.rgb, water.depth_gradient_deep.rgb, smoothstep(0.0, 2.6, depth) * 0.73 * (1.0 - channel));
        let scatter = body * mix(vec3(0.32, 0.39, 0.36), vec3(0.79), flow.z) * (0.48 + 0.94 * crest);
        let reflection = (0.08 + fresnel * 0.62) * smoothstep(-0.16, 0.14, reflected.y);
        let flash = glitter(ray, reflected, light.sun, light.sun_glint, pixel)
                  + glitter(ray, reflected, light.moon, light.moon_glint, pixel);
        let rgb = mix(scatter, sky, reflection) + flash * smoothstep(0.02, 0.46, depth) * (1.0 - 0.6 * flow.z);
        let alpha = mix(base.a, 0.98, max(fresnel, smoothstep(0.0, 1.65, depth)) * (1.0 - channel));
        color = vec4(rgb, alpha);
    }
    color = mix(color, vec4(water.foam_color.rgb, 1.0), saturate(water.foam_color.a * flow.y * flow.z));
    if above && depth < water.shoreline_width {
        let contact = 1.0 - smoothstep(0.2 * water.shoreline_width, water.shoreline_width, depth);
        let uv = p * 0.044 + globals.time * water.surface_noise_scroll;
        let foam = textureSampleLevel(surface_noise_texture, surface_noise_sampler, fract(uv), 0.0).r;
        let rim = contact * water.shoreline_foam.a * mix(0.19, 1.0, smoothstep(0.52, 0.68, foam + 0.15 * contact));
        color = mix(color, vec4(water.shoreline_foam.rgb, 1.0), rim);
    }
    return vec4(color.rgb * water_sun(mesh), color.a * coverage);
}

// 远平面上的分层天空。天气纹理仅用于远景，不参与场景照明。
import bevy_render::view::View;
import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;

// 与相机提取的 Rust 参数保持相同布局。
struct SkyUniform {
    sun_dir: vec3<f32>,
    time: f32,
    preset: u32,
};

@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var<uniform> sky: SkyUniform;
@group(0) @binding(2) var weather: texture_2d<f32>;
@group(0) @binding(3) var weather_sampler: sampler;

// 在云层中面确定连续的云形，以局部厚度和朝阳一侧的密度差表现明暗。
fn cloud_layer(dir: vec3<f32>, sunlight_view: f32, background: vec3<f32>) -> vec3<f32> {
    let altitude = dir.y;
    if altitude < 0.13 {
        return background;
    }

    let slope = dir.xz / max(altitude, 0.22);
    let uv = slope * 0.30 + vec2<f32>(0.00014, 0.00008) * sky.time
        + vec2<f32>(0.80, 0.14);
    let broad = textureSampleLevel(weather, weather_sampler, uv, 0.0).r;
    let detail = textureSampleLevel(weather, weather_sampler, uv * 3.13 + vec2<f32>(0.085, -0.12), 0.0).r;
    let shape = broad * 0.72 + detail * 0.28;
    let thickness = smoothstep(0.435, 0.65, shape);
    let toward_sun = textureSampleLevel(weather, weather_sampler, uv + sky.sun_dir.xz * 0.047, 0.0).r;
    let lit = clamp(0.80 - 0.36 * thickness + (broad - toward_sun) * 2.7, 0.0, 1.0);
    let base_light = vec3<f32>(0.26, 0.36, 0.53);
    let sun_light = vec3<f32>(0.96, 0.96, 0.94)
        + vec3<f32>(0.06, 0.035, 0.01) * sunlight_view;
    let opacity = 1.0 - exp(-3.6 * thickness / mix(0.68, 1.0, altitude));
    let horizon_fade = smoothstep(0.13, 0.41, altitude);
    return mix(background, mix(base_light, sun_light, lit), opacity * horizon_fade);
}

// 稳定的格点随机值用于全天球星点，宽度随经线收敛调整。
fn star_hash(cell: vec2<f32>) -> vec3<f32> {
    let seed = fract(vec3<f32>(cell.xyx) * vec3<f32>(0.1031, 0.1030, 0.0973));
    let mixed = seed + dot(seed, seed.yzx + vec3<f32>(33.33));
    return fract((mixed.xxy + mixed.yzz) * mixed.zyx);
}

// 星点按视线方向固定，不随相机位置或天空动画移动。
fn stars(uv: vec2<f32>, size: vec2<f32>, latitude_scale: f32, richness: f32) -> f32 {
    let grid = uv * size;
    let cell = floor(grid);
    let random = star_hash(vec2<f32>(cell.x - floor(cell.x / size.x) * size.x, cell.y) + size);
    let center = mix(vec2<f32>(0.22), vec2<f32>(0.78), random.xy);
    let distance_to_star = length((fract(grid) - center) * vec2<f32>(max(0.35, latitude_scale), 1.0));
    let visible = smoothstep(1.0 - richness, 1.0, random.z);
    let radius = mix(0.035, 0.115, visible);
    return (1.0 - smoothstep(radius * 0.25, radius, distance_to_star)) * visible;
}

// 用同一张低分辨率天气纹理表现银河尘埃和星云的粗细结构。
fn space_background(dir: vec3<f32>, preset: u32) -> vec3<f32> {
    let axis = normalize(select(vec3<f32>(0.88, 0.44, 0.14), vec3<f32>(0.54, 0.77, 0.27), preset == 3u));
    let east = normalize(cross(vec3<f32>(0.0, 0.0, 1.0), axis));
    let north = cross(axis, east);
    let vertical = clamp(dot(dir, axis), -1.0, 1.0);
    let uv = vec2<f32>(
        atan2(dot(dir, north), dot(dir, east)) / 6.2831853 + 0.5,
        asin(vertical) / 3.1415926 + 0.5
    );
    let latitude_scale = sqrt(max(0.0, 1.0 - vertical * vertical));
    let bright = stars(uv, vec2<f32>(173.0, 86.0), latitude_scale, 0.055);
    let faint = stars(uv, vec2<f32>(419.0, 208.0), latitude_scale, 0.049);
    var background = vec3<f32>(0.0022, 0.0031, 0.0065);
    if preset != 1u {
        let noise_uv = uv * vec2<f32>(2.0, 0.72) + vec2<f32>(0.35, 0.21);
        let dust = textureSampleLevel(weather, weather_sampler, noise_uv, 0.0).r;
        let filament = textureSampleLevel(weather, weather_sampler, noise_uv * 4.0, 0.0).r;
        let band = 1.0 - smoothstep(0.03, 0.35, abs(vertical + (dust - 0.50) * 0.28));
        if preset == 2u {
            background += vec3<f32>(0.14, 0.16, 0.27) * band * smoothstep(0.34, 0.70, dust * 0.68 + filament * 0.32);
            background += vec3<f32>(0.25, 0.31, 0.45) * band * faint;
        } else {
            let clouds = smoothstep(0.32, 0.74, dust * 0.80 + filament * 0.20);
            let edge = 1.0 - smoothstep(0.22, 0.72, abs(vertical + (filament - 0.5) * 0.35));
            let tint = mix(vec3<f32>(0.07, 0.24, 0.34), vec3<f32>(0.35, 0.09, 0.25), smoothstep(0.34, 0.66, dust));
            background += tint * clouds * edge * 0.76;
        }
    }
    return background + vec3<f32>(0.63, 0.75, 0.98) * (bright * 0.83 + faint * 0.25);
}

// 以角度重建背景，略去地平线附近频率过高的云层细节。
@fragment
fn fragment(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let near = view.view_from_clip * vec4<f32>(in.uv * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0), 1.0, 1.0);
    let dir = normalize((view.world_from_view * vec4<f32>(near.xyz / near.w, 0.0)).xyz);
    if sky.preset != 0u {
        return vec4<f32>(space_background(dir, sky.preset), 1.0);
    }
    let altitude = abs(dir.y);
    let horizon = vec3<f32>(0.29, 0.53, 0.80);
    let upper = vec3<f32>(0.037, 0.20, 0.58);
    let lower = vec3<f32>(0.14, 0.36, 0.65);
    var background = mix(horizon, select(lower, upper, dir.y >= 0.0), sqrt(altitude));
    let mu = max(dot(sky.sun_dir, dir), 0.0);
    background += vec3<f32>(0.14, 0.10, 0.048) * pow(mu, 12.0);
    let sun = smoothstep(0.99968, 0.99987, mu);
    background = mix(background, vec3<f32>(1.0, 0.89, 0.73), sun);
    return vec4<f32>(cloud_layer(dir, mu, background), 1.0);
}

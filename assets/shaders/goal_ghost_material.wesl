// 验收预览用连续水波扭动表面纹理，并叠加透明扫光。
import bevy_pbr::render::{mesh_view_bindings::globals, forward_io::VertexOutput, mesh_functions::get_tag};

struct GoalGhostUniform {
    base_color: vec4<f32>,
    // 扫速、波长、相对半宽、波峰不透明度。
    params: vec4<f32>,
    dither: u32,
};

@group(constants::MATERIAL_BIND_GROUP) @binding(0)
var<uniform> material: GoalGhostUniform;
@group(constants::MATERIAL_BIND_GROUP) @binding(1)
var base_color_texture: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2)
var base_color_sampler: sampler;

// 按当前面的纹理方向和比例换算世界位移，兼容旋转面、斜面和图集。
fn wave_uv(p: vec3<f32>, uv: vec2<f32>, offset: vec3<f32>) -> vec2<f32> {
    let dx = dpdx(p);
    let dy = dpdy(p);
    let n = cross(dx, dy);
    let slide = cross(n, offset) / max(dot(n, n), 1e-20);
    return uv + dpdx(uv) * dot(slide, dy) - dpdy(uv) * dot(slide, dx);
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let p = in.world_position.xyz;
    let t = globals.time;
    // 交错的波沿世界坐标传播，靠近格边只收敛垂直于该边的位移。
    let swell = sin(p.yzx * 9.0 + p.zxy * 4.5 + t * vec3<f32>(1.7, -1.3, 1.5));
    let fine = sin(p.zxy * 16.0 - p.yzx * 7.0 + swell + t * vec3<f32>(-2.1, 1.8, -1.6));
    let edge = min(fract(p), 1.0 - fract(p));
    let offset = (0.017 * swell + 0.006 * fine) * smoothstep(vec3<f32>(0.0), vec3<f32>(0.08), edge);
    let tex = textureSample(base_color_texture, base_color_sampler, wave_uv(p, in.uv, offset));
    let color = material.base_color * tex;

    // 原有的透明扫光独立于纹理流动。
    let ripple = 0.085 * sin(dot(p.xz, vec2<f32>(2.1, 1.4)) + t * 1.1)
               + 0.045 * sin(dot(p.xz, vec2<f32>(-1.6, 2.9)) - t * 1.4);
    let axis = normalize(vec3<f32>(0.28, 1.0, 0.18));
    let period = max(material.params.y, 0.001);
    let speed = material.params.x;
    let half = max(material.params.z, 0.001);
    let along = dot(p, axis) + ripple;
    let phase = fract((along - t * speed) / period);
    let dist = min(phase, 1.0 - phase);
    let sweep = 1.0 - smoothstep(0.0, half, dist);

    // 给纯色表面也保留轻微的波光。
    let light = normalize(vec3<f32>(0.38, 0.85, 0.36));
    let shade = 0.83 + 0.17 * dot(normalize(in.world_normal), light) + 0.035 * dot(swell, light);
    // 负值表示瞄准加深，正值表示实物占用，保留纹理透明区域和扫光。
    let tag = get_tag(in.instance_index);
    let state = f32(min(tag, 2000u)) / 1000.0 - 1.0;
    let opacity = mix(material.base_color.a, material.params.w, sweep);
    let focused = mix(opacity, 1.0, 0.7 * max(-state, 0.0));
    var alpha = tex.a * focused * mix(1.0, 0.18, max(state, 0.0));
    var rgb = color.rgb * shade;
    // 验收成功先整组闪白，再由白色亮边自下而上擦除材料和附件。
    if (tag & 0x80000000u) != 0u {
        let progress = f32((tag >> 23u) & 255u) / 255.0;
        let line = f32(bitcast<i32>(tag << 9u) >> 9u) / 256.0;
        // 与 AcceptanceSweep 的投影轴一致，两道波随进度掠过整组表面。
        let axis_tilt = vec3<f32>(-0.22, 1.0, 0.14);
        let bend = 0.050 * sin(dot(p.xz, vec2<f32>(6.8, 4.1)) - progress * 8.0)
                 + 0.018 * sin(dot(p.xz, vec2<f32>(-10.2, 12.5)) + progress * 11.0);
        let distance = dot(p, axis_tilt) + bend - line;
        let flash = 1.0 - smoothstep(0.04, 0.56, progress);
        let glow = 1.0 - smoothstep(0.0, 0.17, abs(distance));
        let core = 1.0 - smoothstep(0.0, 0.045, abs(distance));
        rgb += vec3<f32>(6.0) * flash + vec3<f32>(4.4) * glow + vec3<f32>(7.0) * core;
        alpha = tex.a * smoothstep(-0.085, -0.01, distance);
    }
    // 安卓保留现有不透明管线，用稳定的屏幕像素覆盖率模拟混合。
    if material.dither != 0u {
        let threshold = fract(52.982 * fract(dot(floor(in.position.xy), vec2<f32>(0.06711, 0.00584))));
        if alpha <= threshold {
            discard;
        }
        return vec4<f32>(rgb, 1.0);
    }
    return vec4<f32>(rgb, alpha);
}

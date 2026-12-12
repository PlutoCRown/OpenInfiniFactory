// 验收预览以连续水波改变不透明度，保留原材料的颜色。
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

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let tex = textureSample(base_color_texture, base_color_sampler, in.uv);
    let color = material.base_color * tex;

    // 两道方向不同的缓波在世界空间叠加，跨格和转角处保持连续。
    let p = in.world_position.xyz;
    let t = globals.time;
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

    // 实物进入时连波峰一起淡出，静态明暗只区分各面的朝向。
    let light = normalize(vec3<f32>(0.38, 0.85, 0.36));
    let shade = 0.83 + 0.17 * dot(normalize(in.world_normal), light);
    let occupied = f32(get_tag(in.instance_index)) / 1000.0;
    let alpha = tex.a * mix(material.base_color.a, material.params.w, sweep)
                      * mix(1.0, 0.18, occupied);
    // 安卓保留现有不透明管线，用稳定的屏幕像素覆盖率模拟混合。
    if material.dither != 0u {
        let threshold = fract(52.982 * fract(dot(floor(in.position.xy), vec2<f32>(0.06711, 0.00584))));
        if alpha <= threshold {
            discard;
        }
        return vec4<f32>(color.rgb * shade, 1.0);
    }
    return vec4<f32>(color.rgb * shade, alpha);
}

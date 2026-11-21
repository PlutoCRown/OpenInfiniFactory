// 验收器游玩态：半透明目标材料 + 自下而上亮度扫光
import bevy_pbr::render::{mesh_view_bindings::globals, forward_io::VertexOutput};

struct GoalGhostUniform {
    base_color: vec4<f32>,
    sweep_color: vec4<f32>,
    /// x: 世界单位/秒扫速；y: 光带周期（方块格数）；z: 光带半宽（相对周期 0～0.5）
    params: vec4<f32>,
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

    // 略向 X/Z 倾斜的扫光轴，相连验收器仍共享连续相位
    let axis = normalize(vec3<f32>(0.28, 1.0, 0.18));
    let period = max(material.params.y, 0.001);
    let speed = material.params.x;
    let half = max(material.params.z, 0.001);
    let along = dot(in.world_position.xyz, axis);
    let phase = fract((along - globals.time * speed) / period);
    let dist = min(phase, 1.0 - phase);
    let sweep = 1.0 - smoothstep(0.0, half, dist);

    // 用轻微明暗区分各面；扫光随纹理增亮，保留深色材料的细节。
    let light = normalize(vec3<f32>(0.38, 0.85, 0.36));
    let shade = 0.83 + 0.17 * dot(normalize(in.world_normal), light);
    let lit = color.rgb * (vec3<f32>(shade) + material.sweep_color.rgb * sweep);
    return vec4<f32>(lit, color.a);
}

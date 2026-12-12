// 传送门的紫色螺旋持续发光，传送时整面短暂提亮。
import bevy_pbr::render::{mesh_view_bindings::globals, forward_io::VertexOutput};

struct PortalUniform {
    base_color: vec4<f32>,
    flow_color: vec4<f32>,
    /// x: 螺旋转速；y: 径向条纹密度；z: 臂数；w: 闪烁 0～1
    params: vec4<f32>,
};

@group(constants::MATERIAL_BIND_GROUP) @binding(0)
var<uniform> material: PortalUniform;

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let t = globals.time * material.params.x;
    let density = max(material.params.y, 0.001);
    let arms = max(material.params.z, 1.0);
    let flash = clamp(material.params.w, 0.0, 1.0);

    // 先让中心沿两个不同周期缓慢漂移，再用交错的波纹扭曲整面的坐标。
    let uv = in.uv - vec2<f32>(0.5);
    let drift = 0.052 * sin(vec2<f32>(1.43, 1.09) * t);
    let flow = 0.014 * sin(uv.yx * 17.0 + uv * 9.0 + vec2<f32>(2.7, -2.1) * t)
             + 0.006 * sin(uv * 29.0 - uv.yx * 13.0 + vec2<f32>(-3.4, 3.1) * t);
    let p = uv - drift + flow;
    let radius = length(p) * 2.0;
    let angle = atan2(p.y, select(p.x, 0.00001, radius == 0.0));
    let tau = 6.28318530718;
    let spiral = fract(radius * density - angle * arms / tau - t);
    // 整个周期连续渐变，靠近旋涡中心时把明暗收向中间值。
    let wave = 1.0 - 2.0 * abs(spiral - 0.5);
    let contrast = smoothstep(0.0, 0.16, radius);
    let stripe = mix(0.5, wave, contrast);

    // 对数空间插值保留紫色层次，稍压中间调以收窄亮纹，同时缩小明暗两端的差距。
    let intensity = stripe * (0.62 + 0.38 * stripe);
    let dark = material.base_color.rgb * 1.65;
    let light = material.flow_color.rgb * 12.2;
    // 仅让亮纹顶端逐渐降到原来的七成，保留中间调和传送瞬间的反馈。
    let highlight_scale = 1.0 - 0.30 * smoothstep(0.6, 1.0, intensity);
    let rgb = exp2(mix(log2(dark), log2(light), intensity)) * highlight_scale
            + vec3<f32>(4.0, 1.3, 6.0) * flash;
    // 暗带沿用底色透光率，亮带只向流光的不透明度靠近一半。
    let alpha = mix(material.base_color.a, material.flow_color.a, 0.5 * stripe);
    return vec4<f32>(rgb, mix(alpha, 1.0, flash));
}

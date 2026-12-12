// 只折射已经画好的背景，外壳、螺旋和交互提示由后续通道绘制。
import bevy_pbr::render::{forward_io::VertexOutput, mesh_view_bindings as bindings, mesh_functions::get_tag};
import bevy_pbr::prepass::utils as prepass;

// 两种尺度的起伏固定在世界坐标上，转动视角时折射纹理不会随屏幕滑动。
fn ice_slope(p: vec3<f32>) -> vec3<f32> {
    let broad = sin(p * 10.7 + p.yzx * 6.3 - p.zxy * 4.1);
    let fine = sin(p.zxy * 25.3 + p * 14.1 + broad * 1.8);
    return broad * 0.022 + fine * 0.007;
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    @if(VIEW_TRANSMISSION_TEXTURE) {
        let view = bindings::view;
        let size = vec2<f32>(textureDimensions(bindings::view_transmission_texture));
        let normal = normalize(in.world_normal);
        let slope = ice_slope(in.world_position.xyz);
        let tangent = slope - normal * dot(normal, slope);
        let bend = (view.view_from_world * vec4<f32>(tangent, 0.0)).xy;

        // 按透视投影换算偏移，靠近轮廓逐渐归零，避免拉花相邻方块。
        let edges = min(in.uv, vec2<f32>(1.0) - in.uv);
        let mask = smoothstep(0.0, 0.075, min(edges.x, edges.y));
        let scale = 0.5 * view.viewport.w * view.clip_from_view[1][1] * in.position.w;
        // 验收结构被占用时让折射随目标淡出，其他外壳的标记默认为零。
        let occupied = clamp(f32(get_tag(in.instance_index)) / 1000.0 - 1.0, 0.0, 1.0);
        let offset = bend * vec2<f32>(1.0, -1.0) * mask * min(scale, size.y * 0.7) * (1.0 - occupied);
        let pixel = clamp(in.position.xy + offset, vec2<f32>(0.5), size - 0.5);

        // 反向深度较大的采样点在壳体前方，保留原像素以免前景渗入。
        @if(DEPTH_PREPASS && !WEBGL2)
        if prepass::prepass_depth(vec4<f32>(pixel, 0.0, 1.0), 0u) > in.position.z {
            discard;
        }
        return textureSampleLevel(bindings::view_transmission_texture,
            bindings::view_transmission_sampler, pixel / size, 0.0);
    }
    @else {
        return vec4<f32>(0.0);
    }
}

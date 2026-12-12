// 在朝向相机的透明区域内绘制三维电弧的投影。
import bevy_pbr::render::{
    forward_io::{Vertex, decompress_vertex},
    mesh_functions::get_world_from_local,
    mesh_view_bindings::{globals, view},
    view_transformations::position_world_to_clip,
};

// 光带坐标、主芯投影长度，以及这次火星的首尾位置与亮度。
struct ArcVertex {
    @builtin(position) position: vec4<f32>,
    @location(0) point: vec2<f32>,
    @location(1) @interpolate(flat) span: f32,
    @location(2) @interpolate(flat) spark: vec4<f32>,
    @location(3) @interpolate(flat) spark_light: f32,
    @location(4) @interpolate(flat) phase: vec2<f32>,
};

// 为每段焊线的每次迸发选择不同的时刻、起点和方向。
fn jitter(seed: f32) -> f32 {
    let v = fract(seed * 0.1031);
    return fract(v * (v + 33.33) * (v + v + 66.66));
}

// 线身两端固定在真实交界面，只有外侧两列顶点向外延伸圆头。
@vertex
fn vertex(input: Vertex) -> ArcVertex {
    let local = decompress_vertex(input, input.instance_index);
    let model = get_world_from_local(input.instance_index);
    let center = model[3].xyz;
    let scale = max(length(model[0].xyz), 1e-6);
    let axis = model[0].xyz / scale;
    let eye = normalize(view.world_position - center);
    let lateral = cross(axis, eye);
    let side = normalize(select(view.world_from_view[1].xyz, lateral, dot(lateral, lateral) > 1e-8));
    let along = normalize(cross(eye, side));
    let span = dot(axis, along) * 0.5;
    let corner = local.uv * 2.0 - 1.0;
    let padding = 0.12;
    let end = sign(corner.x);
    let cap = select(0.0, padding, abs(corner.x) > 0.5);
    let anchor = center + model[0].xyz * (0.25 * end);
    let point = vec2<f32>(end * (0.5 * span + cap), corner.y * padding);
    let world = anchor + (along * (end * cap) + side * point.y) * scale;
    let seed = fract(dot(center, vec3<f32>(0.371, 0.613, 0.237)));
    let clock = globals.time + seed * 2.4;
    let event = seed * 97.0 + floor(clock / 2.4);
    let age = (fract(clock / 2.4) * 2.4 - jitter(event + 3.7) * 1.9) / 0.15;
    var spark = vec4<f32>(0.0);
    var spark_light = 0.0;
    if age >= 0.0 && age < 1.0 {
        let angle = jitter(event + 7.1) * 6.283185;
        let radial = (model[1].xyz * cos(angle) + model[2].xyz * sin(angle)) / scale;
        let across = dot(radial, side);
        let outward = normalize(vec2<f32>(dot(radial, along), select(-1.0, 1.0, across >= 0.0) * max(abs(across), 0.65)));
        let origin = vec2<f32>((jitter(event + 1.3) - 0.5) * span * 0.8, 0.0);
        let drift = vec2<f32>(0.13 * sin(age * 22.0 + angle) * span, 0.0);
        let travel = outward + drift;
        let head = origin + travel * (0.029 + 0.084 * age);
        let tail = head - travel * (0.009 + 0.022 * (1.0 - age));
        spark = vec4<f32>(tail, head);
        spark_light = (1.0 - smoothstep(0.45, 1.0, age)) * (0.8 + 0.2 * cos(age * 28.0));
    }
    // 各段错开相位，以约 13 Hz 和 19 Hz 反向抖动。
    let phase = globals.time * vec2<f32>(82.0, -119.0) + seed * vec2<f32>(17.0, 31.0);
    return ArcVertex(position_world_to_clip(world), point, span, spark, spark_light, phase);
}

// 白芯和暖黄光晕共用微小偏移，两端收敛到零以保持接头和圆头稳定。
@fragment
fn fragment(in: ArcVertex) -> @location(0) vec4<f32> {
    let half_span = 0.5 * in.span;
    let inside = half_span - abs(in.point.x);
    let wave = sin(in.point.x * vec2<f32>(21.0, 45.0) + in.phase);
    let offset = smoothstep(0.0, 0.09, inside) * dot(wave, vec2<f32>(0.0028, 0.0013));
    let d = length(vec2<f32>(max(-inside, 0.0), in.point.y - offset));
    let aa = clamp(length(fwidth(in.point)) * 0.5, 0.0005, 0.02);
    let core = 1.0 - smoothstep(0.013 - aa, 0.013 + aa, d);
    let edge = max(d - 0.011, 0.0);
    let glow = exp(-edge * edge / 0.00038);
    var light = mix(vec3<f32>(2.8, 1.65, 0.20) * glow, vec3<f32>(6.0), core);
    if in.spark_light > 0.0 {
        let path = in.spark.zw - in.spark.xy;
        let t = clamp(dot(in.point - in.spark.xy, path) / max(dot(path, path), 1e-9), 0.0, 1.0);
        let r = length(in.point - (in.spark.xy + t * path));
        let fleck = (1.0 - smoothstep(0.004 - aa, 0.004 + aa, r)) * min(1.0, 0.004 / aa);
        light += vec3<f32>(6.0, 3.2, 0.6) * fleck * (0.45 + 0.55 * t) * in.spark_light * (1.0 - core);
    }
    return vec4<f32>(light, 0.0);
}

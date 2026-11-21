// 在游玩相机的颜色通道中由格子范围直接生成编辑框。
import bevy_render::view::View;

// 与相机上的 Rust 编辑框参数保持相同布局。
struct Bounds {
    min: vec3<f32>,
    opacity: f32,
    size: vec3<f32>,
    tint: vec3<f32>,
};

@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var<uniform> boxes: array<Bounds, 2>;

// 在面的两个方向上传递世界单位坐标，使长方形选区的线宽一致。
struct Face {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) @interpolate(flat) extent: vec2<f32>,
    @location(2) @interpolate(flat) box_index: u32,
};

// 每六个顶点组成一个面，先绘制背向观察者的面，再混合近侧面。
@vertex
fn vertex(@builtin(vertex_index) index: u32, @builtin(instance_index) box_index: u32) -> Face {
    let bounds = boxes[box_index];
    let axis = (index / 6u) % 3u;
    let u = (axis + 1u) % 3u;
    let v = (axis + 2u) % 3u;
    let corner = array<vec2<f32>, 6>(
        vec2<f32>(0.0, 0.0), vec2<f32>(1.0, 0.0), vec2<f32>(0.0, 1.0),
        vec2<f32>(0.0, 1.0), vec2<f32>(1.0, 0.0), vec2<f32>(1.0, 1.0)
    )[index % 6u];
    let extent = vec2<f32>(bounds.size[u], bounds.size[v]);
    let camera_positive = view.world_position[axis] >= bounds.min[axis] + 0.5 * bounds.size[axis];
    var world = bounds.min;
    world[axis] += select(0.0, bounds.size[axis], camera_positive == (index >= 18u));
    world[u] += corner.x * extent.x;
    world[v] += corner.y * extent.y;
    return Face(view.clip_from_world * vec4<f32>(world, 1.0), corner * extent, extent, box_index);
}

// 由到两条邻边的距离画出半透明填充、抗锯齿轮廓和选区角标。
@fragment
fn fragment(in: Face) -> @location(0) vec4<f32> {
    let bounds = boxes[in.box_index];
    let distance = min(in.uv, in.extent - in.uv);
    let pixel = max(fwidth(in.uv), vec2<f32>(0.0001));
    let edge = vec2<f32>(1.0) - smoothstep(vec2<f32>(0.0), max(vec2<f32>(0.017), pixel), distance);
    let corner = vec2<f32>(1.0) - smoothstep(vec2<f32>(0.022), vec2<f32>(0.022) + pixel * 0.5, distance);
    let outline = max(max(edge.x, edge.y), min(corner.x, corner.y));
    let alpha = mix(0.24, 1.0, outline) * bounds.opacity;
    return vec4<f32>(bounds.tint, alpha);
}

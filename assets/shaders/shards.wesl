// 每个碎块的顶点共享质心、编号和运动时钟，使用方块原材质完成光照。
import bevy_pbr::render::{
    forward_io::{Vertex, VertexOutput, decompress_vertex},
    mesh_functions::get_world_from_local,
    mesh_view_bindings::globals,
    view_transformations::position_world_to_clip,
};

// 碎裂运动、六面纹理投影和破坏瞬间的局部支撑面。
struct ShardParams {
    clock: vec4<f32>,
    lifetime: vec4<f32>,
    feed: vec3<f32>,
    layers: u32,
    travel: vec4<f32>,
    pivot: vec4<f32>,
    tool: vec4<f32>,
    uv: array<vec4<f32>, 12>,
    support: array<vec4<u32>, 8>,
};

@group(constants::MATERIAL_BIND_GROUP) @binding(100)
var<uniform> motion: ShardParams;

// 同一模板在不同格子、回合拥有不同的弹道与寿命。
fn noise(seed: f32) -> f32 {
    let v = fract(seed * 0.1031);
    return fract(v * (v + 33.33) * (v + v + 66.66));
}

// 九成碎片沿用均匀寿命，其余用平方曲线延长，越接近上限的碎片越少。
fn shard_lifetime(sample: f32) -> f32 {
    let regular = 0.9;
    if sample < regular {
        return mix(motion.lifetime.x, motion.lifetime.y, sample / regular);
    }
    let tail = (sample - regular) / (1.0 - regular);
    return mix(motion.lifetime.y, motion.lifetime.w, tail * tail);
}

// 绕单位轴旋转相对位置和表面法线，保证碎块整体刚性运动。
fn spin(v: vec3<f32>, axis: vec3<f32>, angle: f32) -> vec3<f32> {
    let c = cos(angle);
    return v * c + cross(axis, v) * sin(angle) + axis * dot(axis, v) * (1.0 - c);
}

// 避免正好位于光轴上的碎块出现零方向。
fn unit(v: vec3<f32>, fallback: vec3<f32>) -> vec3<f32> {
    return select(fallback, v * inverseSqrt(max(1e-8,dot(v,v))), dot(v,v) > 1e-8);
}

// 按碎片中心穿过顶面的水平位置查格，超出快照范围时继续下落。
fn supported(layer: u32, xz: vec2<f32>) -> bool {
    let cell = vec2<i32>(floor(xz + 0.5)) + vec2<i32>(5);
    if any(cell < vec2<i32>(0)) || any(cell >= vec2<i32>(11)) {
        return false;
    }
    let bit = u32(cell.y * 11 + cell.x);
    return (motion.support[layer][bit / 32u] & (1u << (bit % 32u))) != 0u;
}

// 从高到低求抛物线下降段与各层的交点，返回首次着地时间和顶面高度。
fn landing(start: vec3<f32>, velocity: vec3<f32>, clearance: f32, age: f32) -> vec2<f32> {
    let rise = max(velocity.y, 0.0);
    let peak = start.y + rise * rise / 36.0;
    for (var layer = 0u; layer < 8u; layer++) {
        if (motion.layers & (1u << layer)) == 0u {
            continue;
        }
        let top = 1.5 - f32(layer);
        if top > peak {
            continue;
        }
        let delta = velocity.y * velocity.y + 36.0 * (start.y - top - clearance);
        let t = max(0.0, (velocity.y + sqrt(max(0.0, delta))) / 18.0);
        if t > age {
            break;
        }
        if supported(layer, start.xz + velocity.xz * t) {
            return vec2<f32>(t, top);
        }
    }
    return vec2<f32>(age, 0.0);
}

// 根据破坏原因决定何时离开母块、如何旋转、落地与消失。
@vertex
fn vertex(input: Vertex) -> VertexOutput {
    var out: VertexOutput;
    if motion.clock.w == 0.0 {
        out.position = vec4<f32>(0.0,0.0,0.0,1.0);
        return out;
    }
    let local = decompress_vertex(input, input.instance_index);
    let model = get_world_from_local(input.instance_index);
    let basis = mat3x3<f32>(model[0].xyz, model[1].xyz, model[2].xyz);
    let origin = model[3].xyz;
    let axis = basis[2];
    let up = vec3<f32>(0.0,1.0,0.0);
    let center = local.color.xyz - 0.5;
    let seed = local.color.w * 1321.0 + dot(origin,vec3<f32>(3.19,15.37,7.31)) + fract(motion.clock.x * 0.17) * 19.0;
    let offset = globals.time - motion.clock.x;
    let clock = select(offset, offset + motion.clock.w, offset < -0.5);
    let span = motion.clock.y;
    let life = shard_lifetime(noise(seed + 8.1));
    // 最晚脱离的碎片也已过期时，跳过这片的受力、弹跳和旋转计算。
    if clock >= span + life {
        out.position = vec4<f32>(0.0,0.0,0.0,1.0);
        return out;
    }
    let rand = vec3<f32>(noise(seed),noise(seed+2.8),noise(seed+5.3));
    let kind = motion.clock.z;
    let laser = kind == 1.0;
    let crush = kind == 2.0;
    let rim = basis * vec3<f32>(center.xy, 0.0);
    let radial = unit(rim,basis[0]);
    let radius = length(rim);
    let feed = motion.feed;
    let depth = dot(basis * center,feed) + 0.5;
    var phase: f32;
    var velocity: vec3<f32>;
    var twist: vec3<f32>;
    if laser {
        // 从光轴向四角破开，每片再沿入射方向获得少量不同的推力。
        let shift = motion.tool.xyz;
        let dist = length(rim - shift * 0.55);
        phase = clamp((dist - 0.11) * 1.42 + rand.x * 0.06,0.0,0.92);
        let direction = unit(rim - shift * (1.0 - phase),radial);
        velocity = direction * (3.8 + rand.y * 2.6)
            + cross(axis,direction) * (rand.z-0.5) * 0.75
            + axis * (0.22 + noise(seed + 11.7) * 0.83);
        twist = cross(axis, direction) + axis * (rand.x - 0.5);
    } else if crush {
        // 压板先压扁整块，受力面先碎，碎片沿两板间的缝隙向外挤出。
        phase = 0.68 + depth * 0.24 + 0.07 * rand.x;
        velocity = radial * (2.6 + 2.5 * rand.y) + axis * (rand.z-0.5) * 0.56 + up * 0.55;
        twist = axis * (rand.z * 2.0 - 1.0) + cross(radial, axis) * 0.55;
    } else {
        // 正向进料时钻尖先碰中心，横向进料时粗端先碰表面。
        let front = abs(dot(axis,feed)) > 0.7;
        let taper = select(0.25 * center.z + abs(dot(rim,cross(feed,axis))) * 0.22, radius * 0.52, front);
        phase = clamp(depth * 0.88 + taper - 0.13 + rand.x * 0.065,0.0,0.95);
        let edge = unit(rim - motion.tool.xyz * (1.0-phase) * select(1.0,0.0,front),radial);
        if feed.y > 0.7 && motion.travel.y > 0.0 {
            // 上方落料保留下冲惯性，按碎块在水平截面的位置向四周散开。
            let horizontal = (basis * center) * vec3<f32>(1.0,0.0,1.0);
            let jitter = (rand - 0.5) * vec3<f32>(0.22,0.0,0.22);
            let outward = unit(horizontal + jitter, vec3<f32>(1.0,0.0,0.0));
            velocity = -up * (2.8 + 1.3 * rand.z) + outward * (1.35 + 1.45 * rand.y);
        } else {
            // 其余进料仍沿钻刃切线甩出。
            let tangent = cross(axis,edge);
            velocity = tangent * (2.7 + 2.2 * rand.y) + edge * (1.1 + rand.z) + axis * (0.25 + rand.x) + up * 0.6;
        }
        twist = axis * 1.4 + edge * 0.4;
    }

    // 每片在脱离前跟随母块，脱离后在自己的世界坐标起点上飞行。
    let detach = phase * span;
    let age = max(0.0,clock-detach);
    let attached = clamp(clock,0.0,detach);
    let left = 1.0 - min(1.0,attached/max(motion.travel.w,0.0001));
    let angle = motion.pivot.w * left;
    var base = motion.travel.xyz * left;
    if motion.pivot.w != 0.0 {
        base = motion.pivot.xyz - spin(motion.pivot.xyz, up, angle);
    }
    var size = vec3<f32>(1.0,1.0,motion.tool.w);
    if crush {
        let push = min(1.0,attached/max(span,0.0001)) * 0.46;
        let bulge = 1.0 + push * push * 0.45;
        size *= vec3<f32>(bulge,bulge,1.0-push);
        base += axis * (push * 0.5);
    }
    let initial = base + spin(basis * (center * size),up,angle);
    let shrink = 1.0 - smoothstep(life-motion.lifetime.z,life,age);
    let scatter = 1.0 - smoothstep(0.0,0.13,age) * select(0.25,0.44,kind == 0.0);
    let scale = shrink * scatter;

    // 弹跳只沿竖直方向，避免已经落地的碎片再滑出支撑格。
    let hit = landing(initial, velocity, 0.14 * select(0.75,0.56,kind == 0.0), age);
    let flight = hit.x;
    let bounce = min(age-flight,0.15);
    var pos = initial + velocity * flight;
    pos.y -= 9.0 * flight * flight;
    if age > flight {
        pos.y = hit.y + 0.14 * scale + 9.0 * bounce * (0.15-bounce);
    }
    let spin_axis = unit(twist + (rand-0.5)*1.25,axis);
    let rotation = (flight + 0.4*bounce) * (5.0 + rand.z*10.0);
    let piece = spin(basis * ((local.position-center) * size),up,angle);
    let normal = spin(basis * normalize(local.normal / size),up,angle);
    let world = origin + pos + spin(piece,spin_axis,rotation) * scale;
    let face = u32(round(local.uv.x))*2u;
    let vertex_pos = vec4<f32>(local.position,1.0);
    let interior = local.uv.y;
    let heat = select(0.0, 1.0 - smoothstep(0.0,0.15,age),laser);
    let interior_color = vec3<f32>(0.62,0.57,0.52) + vec3<f32>(5.0,0.27,0.04)*heat;
    out.position = position_world_to_clip(world);
    out.world_position = vec4<f32>(world,1.0);
    out.world_normal = spin(normal,spin_axis,rotation);
    out.uv = vec2<f32>(dot(motion.uv[face],vertex_pos),dot(motion.uv[face+1u],vertex_pos));
    out.color = vec4<f32>(mix(vec3<f32>(1.0),interior_color,interior),1.0);
    @if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = input.instance_index;
    return out;
}

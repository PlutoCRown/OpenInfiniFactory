use bevy::prelude::IVec3;
use std::sync::mpsc;

/// 三个独立参数可区分省略坐标和只传了部分分量。
pub type Coordinates = [Option<i32>; 3];

/// 单块、电网、结构共用坐标与方块编号，编号优先。
#[derive(Debug)]
pub struct BlockQuery {
    pub coords: Coordinates,
    pub id: Option<u64>,
}

/// 两种调试入口共用的方块筛选条件。
#[derive(Debug)]
pub struct BlocksQuery {
    pub kind: Option<String>,
    pub start: Coordinates,
    pub end: Coordinates,
    pub radius: Option<i32>,
    pub limit: usize,
}

/// Debug HTTP 命令枚举
#[derive(Debug)]
pub enum DebugHttpCommand {
    GetPosBlock(BlockQuery),
    GetBlocks(BlocksQuery),
    GetStructure(BlockQuery, Option<u64>),
    GetPower(BlockQuery),
    GetPlayers,
    GetAcceptors,
    GetStatus,
    GetPerf,
    CaptureScreenshot {
        target: String,
    },
    Run,
    RunOneTurn,
    RunN {
        n: u64,
    },
    SimPause,
    GetLogs {
        limit: usize,
    },
    ClearLogs,
    Help,
    BlockKinds,
    WorldReset,
    BeginSimulation,
    LoadSave {
        name: String,
    },
    SessionExit,
    SessionSave,
    PlaceBlock {
        start: IVec3,
        end: IVec3,
        kind: String,
        facing: String,
    },
    TeleportPlayer {
        x: f32,
        y: f32,
        z: f32,
        yaw: Option<f32>,
        pitch: Option<f32>,
        look_at: Option<(f32, f32, f32)>,
    },
}

/// HTTP 请求：命令 + 回传通道
pub struct DebugHttpRequest {
    pub command: DebugHttpCommand,
    pub respond_to: mpsc::Sender<String>,
}

/// 解析别名和表单参数，GET 查询与兼容 GET/POST 的控制指令共用参数读取。
pub fn parse_http_request(request: &tiny_http::Request) -> DebugHttpCommand {
    use DebugHttpCommand::*;
    let method = request.method().as_str().to_ascii_uppercase();
    let mut url = request.url().split('?');
    let path = url
        .next()
        .unwrap_or_default()
        .trim_end_matches('/')
        .to_ascii_lowercase();
    let params = parse_query(url.next().unwrap_or_default());
    // 多个别名按原协议顺序选择，首个值无法解析时不回退到其他别名。
    macro_rules! number {
        ($key:literal $(, $alias:literal)*) => {
            params.get($key)$(.or_else(|| params.get($alias)))*.and_then(|s| s.parse().ok())
        };
    }
    let text = |key: &str, default: &str| {
        params
            .get(key)
            .cloned()
            .unwrap_or_else(|| default.to_owned())
    };
    let start = [number!("x"), number!("y"), number!("z")];
    let end = [number!("x1"), number!("y1"), number!("z1")];
    let block = BlockQuery {
        coords: start,
        id: number!("id"),
    };
    let limit: usize = number!("limit").unwrap_or(100);
    match (method.as_str(), path.as_str()) {
        ("GET", "/getposblock" | "/getblock" | "/block") => GetPosBlock(block),
        ("GET", "/blocks" | "/blocklist") => GetBlocks(BlocksQuery {
            kind: params.get("kind").cloned(),
            start,
            end,
            radius: number!("radius"),
            limit: limit.clamp(1, 1000),
        }),
        ("GET", "/getstructure" | "/structure") => GetStructure(
            BlockQuery {
                coords: start,
                id: number!("blockid", "block_id"),
            },
            number!("id", "structureid", "structure_id"),
        ),
        ("GET", "/power") => GetPower(block),
        ("GET", "/players") => GetPlayers,
        ("GET", "/acceptors") => GetAcceptors,
        ("GET", "/status") => GetStatus,
        ("GET", "/perf") => GetPerf,
        ("GET", "/blockkinds") => BlockKinds,
        ("GET", "/logs") => GetLogs { limit },
        ("DELETE", "/logs") | ("POST", "/clearlogs") => ClearLogs,
        ("GET" | "POST", "/screenshot") => CaptureScreenshot {
            target: text("target", "window"),
        },
        ("GET" | "POST", "/world/reset") => WorldReset,
        ("GET" | "POST", "/beginsimulation" | "/sim/begin") => BeginSimulation,
        ("GET" | "POST", "/sim/pause") => SimPause,
        ("GET" | "POST", "/loadsave" | "/session/enter") => LoadSave {
            name: text("name", ""),
        },
        ("GET" | "POST", "/session/exit") => SessionExit,
        ("GET" | "POST", "/session/save") => SessionSave,
        ("GET" | "POST", "/world/place") => PlaceBlock {
            start: IVec3::from_array(start.map(Option::unwrap_or_default)),
            end: IVec3::from_array(std::array::from_fn(|i| {
                end[i].or(start[i]).unwrap_or_default()
            })),
            kind: text("kind", ""),
            facing: text("facing", "North"),
        },
        ("GET" | "POST", "/run") => Run,
        ("GET" | "POST", "/runoneturn") => RunOneTurn,
        ("GET" | "POST", "/runn" | "/sim/run") => RunN {
            n: number!("n").unwrap_or(1).max(1),
        },
        ("GET" | "POST", "/players/0/teleport") => TeleportPlayer {
            x: number!("x").unwrap_or(0.0),
            y: number!("y").unwrap_or(0.0),
            z: number!("z").unwrap_or(0.0),
            yaw: number!("yaw"),
            pitch: number!("pitch"),
            look_at: params.get("lookat").and_then(|v| parse_look_at(v)),
        },
        _ => Help,
    }
}

/// 将逗号分隔的目标坐标转成浮点数。
fn parse_look_at(value: &str) -> Option<(f32, f32, f32)> {
    let mut parts = value.split(',');
    let x = parts.next()?.trim().parse().ok()?;
    let y = parts.next()?.trim().parse().ok()?;
    let z = parts.next()?.trim().parse().ok()?;
    Some((x, y, z))
}

/// 解码 URL 查询参数，支持带斜杠的解法路径、空格和中文。
fn parse_query(query: &str) -> std::collections::HashMap<String, String> {
    query
        .split('&')
        .filter_map(|pair| {
            let mut parts = pair.splitn(2, '=');
            Some((
                decode_query_component(parts.next()?)?.to_ascii_lowercase(),
                decode_query_component(parts.next().unwrap_or(""))?,
            ))
        })
        .collect()
}

/// 按表单 URL 编码解析字节；不完整或非 UTF-8 的参数不参与命令。
fn decode_query_component(value: &str) -> Option<String> {
    let mut decoded = Vec::with_capacity(value.len());
    let mut bytes = value.bytes();
    while let Some(byte) = bytes.next() {
        match byte {
            b'+' => decoded.push(b' '),
            b'%' => {
                let high = char::from(bytes.next()?).to_digit(16)? as u8;
                let low = char::from(bytes.next()?).to_digit(16)? as u8;
                decoded.push((high << 4) | low);
            }
            byte => decoded.push(byte),
        }
    }
    String::from_utf8(decoded).ok()
}

/// 端点帮助 JSON
pub fn help_json() -> String {
    serde_json::json!({
        "ok": true,
        "endpoints": [
            {"method": "GET", "path": "/block?x=&y=&z=|/block?id=", "desc": "block at coordinate or by id (alias /getPosBlock)"},
            {"method": "GET", "path": "/blocks?kind=&x=&y=&z=&x1=&y1=&z1=&radius=&limit=", "desc": "list block instances by kind, inclusive range or nearest distance; limit is capped at 1000"},
            {"method": "GET", "path": "/structure?id=|/blockId=|x=&y=&z=", "desc": "structure by id / block id / position"},
            {"method": "GET", "path": "/power?x=&y=&z=|/power?id=", "desc": "signal network (wires + devices) at position/block id"},
            {"method": "GET", "path": "/players", "desc": "player camera position + look target"},
            {"method": "GET", "path": "/acceptors", "desc": "acceptor structures with accepted counts"},
            {"method": "GET", "path": "/status", "desc": "session + simulation + current save path/dirty/exit_requires_save snapshot"},
            {"method": "GET", "path": "/perf", "desc": "load_ms + sim turn + frame timing"},
            {"method": "POST", "path": "/screenshot?target=window|gameplay|showcase", "desc": "capture the embedded game window, gameplay view or startup showcase texture to a temporary PNG"},
            {"method": "GET", "path": "/blockKinds", "desc": "all registered block kinds"},
            {"method": "POST", "path": "/session/enter?name=", "desc": "load save (alias /loadSave)"},
            {"method": "POST", "path": "/session/exit", "desc": "exit world / reset headless session"},
            {"method": "POST", "path": "/session/save", "desc": "save current world (embedded only; headless tests are ephemeral)"},
            {"method": "POST", "path": "/world/reset", "desc": "clear session world"},
            {"method": "POST", "path": "/world/place?x=&y=&z=&kind=&facing=&x1=&y1=&z1=", "desc": "place block(s) in inclusive AABB (omit x1/y1/z1 for one cell)"},
            {"method": "POST", "path": "/sim/begin", "desc": "begin simulation (alias /beginSimulation)"},
            {"method": "POST", "path": "/sim/pause", "desc": "stop continuous run"},
            {"method": "POST", "path": "/sim/run?n=", "desc": "advance N turns (alias /runN)"},
            {"method": "POST", "path": "/runOneTurn", "desc": "advance one turn"},
            {"method": "POST", "path": "/players/0/teleport?x=&y=&z=&yaw=&pitch=&lookAt=", "desc": "teleport player (embedded)"},
            {"method": "GET", "path": "/logs?limit=100", "desc": "recent simulation logs"},
            {"method": "DELETE", "path": "/logs", "desc": "clear logs"},
        ]
    })
    .to_string()
}

/// 错误响应
pub fn json_error(message: &str) -> String {
    serde_json::json!({ "ok": false, "error": message }).to_string()
}

/// 成功响应（合并 ok:true）
pub fn json_ok(data: serde_json::Value) -> String {
    let mut value = data;
    if let Some(object) = value.as_object_mut() {
        object.insert("ok".into(), true.into());
    }
    value.to_string()
}

use std::sync::mpsc;

/// 两种调试入口共用的方块筛选条件。
#[derive(Debug)]
pub struct BlocksQuery {
    pub kind: Option<String>,
    pub x: Option<i32>,
    pub y: Option<i32>,
    pub z: Option<i32>,
    pub x1: Option<i32>,
    pub y1: Option<i32>,
    pub z1: Option<i32>,
    pub radius: Option<i32>,
    pub limit: usize,
}

/// Debug HTTP 命令枚举
#[derive(Debug)]
pub enum DebugHttpCommand {
    GetPosBlock {
        x: Option<i32>,
        y: Option<i32>,
        z: Option<i32>,
        block_id: Option<u64>,
    },
    GetBlocks(BlocksQuery),
    GetStructure {
        x: Option<i32>,
        y: Option<i32>,
        z: Option<i32>,
        block_id: Option<u64>,
        structure_id: Option<u64>,
    },
    GetPower {
        x: Option<i32>,
        y: Option<i32>,
        z: Option<i32>,
        block_id: Option<u64>,
    },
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
        x: i32,
        y: i32,
        z: i32,
        /// 对角点；缺省则只放 (x,y,z) 单格
        x1: Option<i32>,
        y1: Option<i32>,
        z1: Option<i32>,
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

#[cfg(not(target_arch = "wasm32"))]
pub fn parse_http_request(request: &tiny_http::Request) -> DebugHttpCommand {
    let method = request.method().as_str().to_ascii_uppercase();
    let path = request.url().split('?').next().unwrap_or("/");
    let path = path.trim_end_matches('/').to_ascii_lowercase();
    let path = if path.is_empty() { "/".into() } else { path };

    let query = request.url().split('?').nth(1).unwrap_or_default();
    let params = parse_query(query);

    match (method.as_str(), path.as_str()) {
        ("GET", "/") | ("GET", "/help") => DebugHttpCommand::Help,
        ("GET", "/getposblock") | ("GET", "/getblock") | ("GET", "/block") => {
            DebugHttpCommand::GetPosBlock {
                x: params.get("x").and_then(|v| v.parse().ok()),
                y: params.get("y").and_then(|v| v.parse().ok()),
                z: params.get("z").and_then(|v| v.parse().ok()),
                block_id: params.get("id").and_then(|v| v.parse().ok()),
            }
        }
        ("GET", "/blocks") | ("GET", "/blocklist") => DebugHttpCommand::GetBlocks(BlocksQuery {
            kind: params.get("kind").cloned(),
            x: params.get("x").and_then(|v| v.parse().ok()),
            y: params.get("y").and_then(|v| v.parse().ok()),
            z: params.get("z").and_then(|v| v.parse().ok()),
            x1: params.get("x1").and_then(|v| v.parse().ok()),
            y1: params.get("y1").and_then(|v| v.parse().ok()),
            z1: params.get("z1").and_then(|v| v.parse().ok()),
            radius: params.get("radius").and_then(|v| v.parse().ok()),
            limit: params
                .get("limit")
                .and_then(|v| v.parse().ok())
                .unwrap_or(100)
                .clamp(1, 1000),
        }),
        ("GET", "/getstructure") | ("GET", "/structure") => DebugHttpCommand::GetStructure {
            x: params.get("x").and_then(|v| v.parse().ok()),
            y: params.get("y").and_then(|v| v.parse().ok()),
            z: params.get("z").and_then(|v| v.parse().ok()),
            block_id: params
                .get("blockid")
                .or_else(|| params.get("block_id"))
                .and_then(|v| v.parse().ok()),
            structure_id: params
                .get("id")
                .or_else(|| params.get("structureid"))
                .or_else(|| params.get("structure_id"))
                .and_then(|v| v.parse().ok()),
        },
        ("GET", "/power") => DebugHttpCommand::GetPower {
            x: params.get("x").and_then(|v| v.parse().ok()),
            y: params.get("y").and_then(|v| v.parse().ok()),
            z: params.get("z").and_then(|v| v.parse().ok()),
            block_id: params.get("id").and_then(|v| v.parse().ok()),
        },
        ("GET", "/players") => DebugHttpCommand::GetPlayers,
        ("GET", "/acceptors") => DebugHttpCommand::GetAcceptors,
        ("GET", "/status") => DebugHttpCommand::GetStatus,
        ("GET", "/perf") => DebugHttpCommand::GetPerf,
        ("GET", "/screenshot") | ("POST", "/screenshot") => DebugHttpCommand::CaptureScreenshot {
            target: params
                .get("target")
                .cloned()
                .unwrap_or_else(|| "window".to_owned()),
        },
        ("GET", "/blockkinds") => DebugHttpCommand::BlockKinds,
        ("GET", "/logs") => DebugHttpCommand::GetLogs {
            limit: params
                .get("limit")
                .and_then(|v| v.parse().ok())
                .unwrap_or(100),
        },
        ("POST", "/world/reset") | ("GET", "/world/reset") => DebugHttpCommand::WorldReset,
        ("POST", "/beginsimulation")
        | ("GET", "/beginsimulation")
        | ("POST", "/sim/begin")
        | ("GET", "/sim/begin") => DebugHttpCommand::BeginSimulation,
        ("POST", "/sim/pause") | ("GET", "/sim/pause") => DebugHttpCommand::SimPause,
        ("POST", "/loadsave")
        | ("GET", "/loadsave")
        | ("POST", "/session/enter")
        | ("GET", "/session/enter") => DebugHttpCommand::LoadSave {
            name: params.get("name").cloned().unwrap_or_default(),
        },
        ("POST", "/session/exit") | ("GET", "/session/exit") => DebugHttpCommand::SessionExit,
        ("POST", "/session/save") | ("GET", "/session/save") => DebugHttpCommand::SessionSave,
        ("POST", "/world/place") | ("GET", "/world/place") => DebugHttpCommand::PlaceBlock {
            x: params.get("x").and_then(|v| v.parse().ok()).unwrap_or(0),
            y: params.get("y").and_then(|v| v.parse().ok()).unwrap_or(0),
            z: params.get("z").and_then(|v| v.parse().ok()).unwrap_or(0),
            x1: params.get("x1").and_then(|v| v.parse().ok()),
            y1: params.get("y1").and_then(|v| v.parse().ok()),
            z1: params.get("z1").and_then(|v| v.parse().ok()),
            kind: params.get("kind").cloned().unwrap_or_default(),
            facing: params
                .get("facing")
                .cloned()
                .unwrap_or_else(|| "North".into()),
        },
        ("POST", "/run") | ("GET", "/run") => DebugHttpCommand::Run,
        ("POST", "/runoneturn") | ("GET", "/runoneturn") => DebugHttpCommand::RunOneTurn,
        ("POST", "/runn") | ("GET", "/runn") | ("POST", "/sim/run") | ("GET", "/sim/run") => {
            DebugHttpCommand::RunN {
                n: params
                    .get("n")
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(1)
                    .max(1),
            }
        }
        ("POST", "/players/0/teleport") | ("GET", "/players/0/teleport") => {
            DebugHttpCommand::TeleportPlayer {
                x: params.get("x").and_then(|v| v.parse().ok()).unwrap_or(0.0),
                y: params.get("y").and_then(|v| v.parse().ok()).unwrap_or(0.0),
                z: params.get("z").and_then(|v| v.parse().ok()).unwrap_or(0.0),
                yaw: params.get("yaw").and_then(|v| v.parse().ok()),
                pitch: params.get("pitch").and_then(|v| v.parse().ok()),
                look_at: params.get("lookat").and_then(|v| parse_look_at(v)),
            }
        }
        ("DELETE", "/logs") | ("POST", "/clearlogs") => DebugHttpCommand::ClearLogs,
        _ => DebugHttpCommand::Help,
    }
}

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

/// 验证标准 URL 客户端编码后仍可寻址解法和非 ASCII 名称。
#[cfg(test)]
mod query_tests {
    use super::*;

    /// 分隔符只拆原始参数，编码后的斜杠、加号和等号保留为值。
    #[test]
    fn encoded_solution_paths_and_values_are_decoded() {
        let params =
            parse_query("NAME=world_2%2Fsolutions%2Fsolution&label=%E6%B5%8B%E8%AF%95+%2B%3D%26");
        assert_eq!(params["name"], "world_2/solutions/solution");
        assert_eq!(params["label"], "测试 +=&");
        assert!(parse_query("name=%FF&other=%2").is_empty());
    }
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

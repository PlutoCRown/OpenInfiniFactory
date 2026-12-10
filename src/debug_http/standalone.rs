use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use oif_sim::SimSession;

use super::protocol::{DebugHttpRequest, parse_http_request};
use super::router::Target;

/// 无头调试状态：自有 SimSession + 当前存档与加载耗时
#[derive(Default)]
pub struct HeadlessDebugState {
    pub session: SimSession,
    /// 最近一次 loadSave / session enter 的存档名
    pub current_save: Option<String>,
    /// 最近一次加载耗时（毫秒）
    pub last_load_ms: Option<f64>,
    /// 当前无头会话相对磁盘存档是否有未保存修改
    pub dirty: bool,
}

impl HeadlessDebugState {
    /// 启动读档和运行中切换共用同一提交点，解码失败不修改当前会话。
    pub fn load(&mut self, name: String) -> Result<f64, String> {
        let elapsed = super::world_ops::load_save_into_session(&mut self.session, &name)?;
        self.current_save = Some(name);
        self.last_load_ms = Some(elapsed);
        self.dirty = false;
        Ok(elapsed)
    }
}

/// 只有串行消费请求的线程拥有无头世界。
pub fn run_headless_server(mut state: HeadlessDebugState, port: u16) {
    let Some(requests) = listen(port) else { return };
    for request in requests {
        let body = Target::Headless(&mut state).route(request.command);
        let _ = request.respond_to.send(body);
    }
}

/// 先绑定回环地址，端口被占用时不向游戏界面登记无效的服务。
pub(super) fn listen(port: u16) -> Option<mpsc::Receiver<DebugHttpRequest>> {
    let server = tiny_http::Server::http(("127.0.0.1", port))
        .map_err(|e| eprintln!("debug HTTP failed to bind 127.0.0.1:{port}: {e}"))
        .ok()?;
    let (tx, rx) = mpsc::channel();
    eprintln!(
        "OpenInfiniFactory debug HTTP: http://{}",
        server.server_addr()
    );
    thread::spawn(move || run_http_thread(server, tx));
    Some(rx)
}

/// 两种宿主共用请求解析、响应超时和跨域头。
fn run_http_thread(server: tiny_http::Server, request_tx: mpsc::Sender<DebugHttpRequest>) {
    for request in server.incoming_requests() {
        let (response_tx, response_rx) = mpsc::channel();
        let command = parse_http_request(&request);
        if request_tx
            .send(DebugHttpRequest {
                command,
                respond_to: response_tx,
            })
            .is_err()
        {
            break;
        }

        let (status, body) = match response_rx.recv_timeout(Duration::from_secs(30)) {
            Ok(body) => (200, body),
            Err(_) => (504, r#"{"ok":false,"error":"handler timeout"}"#.into()),
        };
        let response = tiny_http::Response::from_string(body)
            .with_status_code(status)
            .with_header(
                tiny_http::Header::from_bytes(&b"Content-Type"[..], &b"application/json"[..])
                    .expect("valid header"),
            )
            .with_header(
                tiny_http::Header::from_bytes(&b"Access-Control-Allow-Origin"[..], &b"*"[..])
                    .expect("valid header"),
            );
        let _ = request.respond(response);
    }
}

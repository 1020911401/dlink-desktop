//! OpenCode 接入测试：
//! 1) `opencode_route` 识别 Zen / Go / 其他网关的 base_url；
//! 2) 用 rig 的 OpenCode Go 方言对本地假服务器发请求，确认自动带上 `x-opencode-session`
//!    且路径是 `/openai/v1/chat/completions`（Go 网关缺这个头会 400 MissingSessionID）。

use dlink_desktop::ai::opencode_route;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

fn start_fake(captured: Arc<Mutex<Vec<String>>>) -> String {
    let l = TcpListener::bind("127.0.0.1:0").expect("bind");
    let addr = l.local_addr().unwrap();
    std::thread::spawn(move || {
        for stream in l.incoming() {
            let Ok(mut s) = stream else { continue };
            let mut buf = Vec::new();
            let mut tmp = [0u8; 4096];
            let mut body: Vec<u8> = Vec::new();
            'read: loop {
                let n = s.read(&mut tmp).unwrap_or(0);
                if n == 0 {
                    break 'read;
                }
                buf.extend_from_slice(&tmp[..n]);
                if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                    let header = String::from_utf8_lossy(&buf[..pos]).to_lowercase();
                    let clen: usize = header
                        .lines()
                        .find_map(|l| l.strip_prefix("content-length:").map(|v| v.trim().parse().unwrap_or(0)))
                        .unwrap_or(0);
                    let start = pos + 4;
                    if buf.len() >= start + clen {
                        body = buf[start..start + clen].to_vec();
                        break 'read;
                    }
                }
            }
            captured.lock().unwrap().push(String::from_utf8_lossy(&buf[..]).into_owned());
            let _ = body;
            let json = r#"{"id":"chatcmpl-1","object":"chat.completion","created":1,"model":"minimax-m3",
"choices":[{"index":0,"message":{"role":"assistant","content":"好"},"finish_reason":"stop"}],
"usage":{"prompt_tokens":3,"completion_tokens":1,"total_tokens":4}}"#;
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                json.len(),
                json
            );
            let _ = s.write_all(resp.as_bytes());
            let _ = s.flush();
        }
    });
    format!("http://{addr}")
}

#[test]
fn opencode_route_detects_zen_go_and_others() {
    assert_eq!(opencode_route("https://opencode.ai/inference/go/openai/v1"), Some(true));
    assert_eq!(opencode_route("https://opencode.ai/inference/go/openai/v1/"), Some(true));
    assert_eq!(opencode_route("https://opencode.ai/inference/go"), Some(true));
    assert_eq!(opencode_route("https://opencode.ai/inference/openai/v1"), Some(false));
    assert_eq!(opencode_route("https://opencode.ai/inference/anthropic"), Some(false));
    assert_eq!(opencode_route("https://api.deepseek.com/v1"), None);
    assert_eq!(opencode_route("http://127.0.0.1:4567/v1"), None);
    assert_eq!(opencode_route(""), None);
}

#[test]
fn opencode_go_dialect_sends_session_header_and_chat_path() {
    let captured: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let base = start_fake(captured.clone());
    // rig 的 friend-env 入口：OPENCODE_API_KEY + OPENCODE_GO_BASE_URL 指向本地假服务器
    #[allow(unused_unsafe)]
    unsafe {
        std::env::set_var("OPENCODE_API_KEY", "oc_sk_test_key");
        std::env::set_var("OPENCODE_GO_BASE_URL", &base);
    }
    let client = rig::providers::opencode::go_from_env().expect("go_from_env 应成功");
    let model = client.chat("minimax-m3");
    let agent = rig::agent::AgentBuilder::new(model).build();
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().expect("rt");
    let out = rt
        .block_on(async { agent.prompt("你好").await })
        .expect("prompt 应成功");
    assert!(out.output().contains('好'), "回复文本: {:?}", out.output());

    let req = captured.lock().unwrap().first().cloned().unwrap_or_default();
    let lower = req.to_lowercase();
    assert!(
        lower.contains("x-opencode-session:"),
        "Go 方言必须带 x-opencode-session 头；实际请求头:\n{}",
        req.lines().take(12).collect::<Vec<_>>().join("\n")
    );
    assert!(
        req.starts_with("POST /openai/v1/chat/completions"),
        "路径应为 /openai/v1/chat/completions；实际请求行: {}",
        req.lines().next().unwrap_or("")
    );
    assert!(lower.contains("authorization: bearer oc_sk_test_key"), "应带 Bearer key");
}

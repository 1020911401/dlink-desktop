//! rig 接线的端到端测试：本机起一个极简的 OpenAI 兼容 /chat/completions 假服务器，
//! 第一轮回两个 tool_calls（ac_temp / fan），第二轮（收到工具结果后）回最终文本，
//! 验证 `ai::request` 通过 rig 的 Agent + 标准 tool calling 能跑出正确的 AiPlan。

use dlink_desktop::ai::{self, AiAction, AiConfig};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

fn start_fake_server() -> (String, Arc<AtomicUsize>) {
    let l = TcpListener::bind("127.0.0.1:0").expect("bind");
    let addr = l.local_addr().unwrap();
    let hits = Arc::new(AtomicUsize::new(0));
    let hits2 = hits.clone();
    std::thread::spawn(move || {
        for stream in l.incoming() {
            let Ok(mut s) = stream else { continue };
            // 读头部 + body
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
            let body_s = String::from_utf8_lossy(&body).to_string();
            let n = hits2.fetch_add(1, Ordering::SeqCst);
            // 第二轮（请求里带 tool 结果）→ 最终文本；第一轮 → 两个 tool_calls
            let json = if n == 0 {
                assert!(body_s.contains("\"tools\""), "第一轮请求应带 tools: {}", &body_s[..body_s.len().min(400)]);
                r#"{"id":"chatcmpl-1","object":"chat.completion","created":1,"model":"deepseek-chat",
"choices":[{"index":0,"message":{"role":"assistant","content":null,"tool_calls":[
 {"id":"call_1","type":"function","function":{"name":"ac_temp","arguments":"{\"target\":24}"}},
 {"id":"call_2","type":"function","function":{"name":"fan","arguments":"{\"level\":5}"}}]},"finish_reason":"tool_calls"}],
"usage":{"prompt_tokens":10,"completion_tokens":5,"total_tokens":15}}"#
            } else {
                assert!(body_s.contains("\"role\":\"tool\""), "第二轮请求应带 tool 结果: {}", &body_s[..body_s.len().min(400)]);
                r#"{"id":"chatcmpl-2","object":"chat.completion","created":2,"model":"deepseek-chat",
"choices":[{"index":0,"message":{"role":"assistant","content":"已把主驾调到 24 度，风量 5 档"},"finish_reason":"stop"}],
"usage":{"prompt_tokens":20,"completion_tokens":8,"total_tokens":28}}"#
            };
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                json.len(),
                json
            );
            let _ = s.write_all(resp.as_bytes());
            let _ = s.flush();
        }
    });
    (format!("http://{addr}/v1"), hits)
}

#[test]
fn rig_agent_runs_tool_calling_round_trip() {
    let (base, hits) = start_fake_server();
    let cfg = AiConfig { base_url: base, model: "deepseek-chat".into(), api_key: "sk-test".into() };
    let plan = ai::request(&cfg, "我有点冷，风大一点", "当前状态：主驾22度").expect("rig 请求应成功");
    assert_eq!(hits.load(Ordering::SeqCst), 2, "应有两轮（tool_call → 最终文本）");
    assert_eq!(plan.say, "已把主驾调到 24 度，风量 5 档");
    assert_eq!(
        plan.actions,
        vec![AiAction::AcTemp { passenger: false, target: 24.0 }, AiAction::Fan(5)],
        "应从 tool_calls 解析出 ac_temp 和 fan"
    );
}

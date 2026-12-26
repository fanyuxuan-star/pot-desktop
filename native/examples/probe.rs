//! Protocol test fixture, not a real speech or recognition engine.
use serde_json::{json, Value};
fn main() {
    let v: Value = serde_json::from_reader(std::io::stdin()).unwrap();
    assert_eq!(v["version"], 1);
    let reply = match v["kind"].as_str().unwrap() {
        "ocr" if v["input"].as_str().unwrap().ends_with(".png") => json!({"text":"image accepted"}),
        "tts" if v["input"] == "wait" => {
            std::thread::sleep(std::time::Duration::from_secs(10));
            json!({"ok":true})
        }
        "tts" if v["input"] == "hello" => json!({"ok":true}),
        "translate" => {
            json!({"text":format!("{}:{}",v["target"].as_str().unwrap(),v["input"].as_str().unwrap())})
        }
        _ => json!({"error":"bad input"}),
    };
    println!("{reply}");
}

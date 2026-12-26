// One-shot UTF-8 JSON plugin. Uses the dictionary beside this executable.
use serde_json::{json, Value};
use std::{collections::BTreeMap, fs, io};
fn main() {
    let result = lookup().unwrap_or_else(|e| json!({"error":e.to_string()}));
    println!("{result}");
}
fn lookup() -> Result<Value, Box<dyn std::error::Error>> {
    let msg: Value = serde_json::from_reader(io::stdin())?;
    if msg["kind"] != "translate" || msg["version"] != 1 {
        return Ok(json!({"error":"需要 translate v1 请求"}));
    }
    let s = msg["input"]
        .as_str()
        .unwrap_or("")
        .trim()
        .trim_end_matches(['!', '！', '。', '.'])
        .to_lowercase();
    let dict: BTreeMap<String, String> = serde_json::from_str(&fs::read_to_string("words.json")?)?;
    let text = match msg["target"].as_str() {
        Some("zh-CN") => dict.get(&s),
        Some("en") => dict
            .iter()
            .find_map(|(k, v)| if v == &s { Some(k) } else { None }),
        _ => None,
    };
    Ok(match text {
        Some(text) => json!({"text":text}),
        None => json!({"error":"离线词典示例未收录该词。试试 hello 或切换至翻译服务。"}),
    })
}

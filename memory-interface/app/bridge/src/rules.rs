//! Keep read_rules, handshake instructions and parameter guidance on one source.
use serde_json::{Value, json};
const DESIGN: &str = include_str!("../../../DESIGN.md");
pub const VERSION: &str = "v3.2";
pub const REMINDER: &str = "心智模型不够时才查；完成任务时记得写";

fn chapters() -> impl Iterator<Item = (&'static str, &'static str, &'static str)> {
    DESIGN
        .split_once("## 附录 A：")
        .and_then(|(_, appendix)| appendix.split_once("## 附录 B："))
        .into_iter()
        .flat_map(|(body, _)| body.split("\n### ").skip(1))
        .filter_map(|section| {
            let (heading, body) = section.split_once('\n')?;
            let (id, title) = heading.split_once(' ')?;
            let text = body.trim();
            let text = text
                .strip_prefix("```\n")
                .and_then(|b| b.split_once("\n```"))
                .map_or(text, |(block, _)| block);
            Some((id, title, text))
        })
}

pub fn chapter(section: &str) -> Result<&'static str, String> {
    chapters()
        .find(|(id, _, _)| *id == section)
        .map(|(_, _, text)| text)
        .ok_or_else(|| "没有这一节，请用 A.1 至 A.12 或省略 section 查看目录".into())
}

pub fn read(args: Value) -> Result<Value, String> {
    let args = args.as_object().ok_or("请用对象传递参数")?;
    if args.keys().any(|key| key != "section") {
        return Err("read_rules 只接受 section 参数".into());
    }
    match args.get("section") {
        None => {
            let toc: Vec<_> = chapters()
                .map(|(id, title, _)| format!("{id} {title}"))
                .collect();
            if toc.len() != 12 {
                return Err("读写规范目录不完整".into());
            }
            Ok(json!({"sections":toc}))
        }
        Some(value) => {
            let section = value.as_str().ok_or("section 应为 A.2 这样的小节号")?;
            Ok(json!({"section":section,"text":chapter(section)?}))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rules_are_versioned_and_limited_to_appendix_a() {
        assert!(DESIGN.contains(&format!("读写规范 {VERSION}（全文）")));
        let instructions = chapter("A.1").unwrap();
        assert!(instructions.starts_with("Hummingbird 是"));
        assert!(instructions.len() <= 2048);
        assert!(instructions.ends_with("read_rules。"));
        assert_eq!(
            read(json!({})).unwrap()["sections"]
                .as_array()
                .unwrap()
                .len(),
            12
        );
        for index in 1..=12 {
            let section = format!("A.{index}");
            let body = chapter(&section).unwrap();
            assert!(!body.is_empty());
            assert!(!body.contains("## 附录 B"));
        }
        assert!(chapter("A.10").unwrap().contains("批量部分失败"));
        assert!(chapter("A.12").unwrap().contains("记忆列表"));
        assert!(read(json!({"section":"B"})).is_err());
        assert!(read(json!({"section":null})).is_err());
    }
}

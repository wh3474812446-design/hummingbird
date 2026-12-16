//! DESIGN 附录 C。这里的错误会进入拒收日志，绝不回显未通过检查的输入。
use regex::Regex;
use std::{collections::BTreeSet, sync::LazyLock};
use unicode_normalization::UnicodeNormalization;

pub(super) fn normalize(s: &str) -> String {
    s.trim().nfkc().collect()
}

macro_rules! pattern {
    ($s:expr) => {{
        static RE: LazyLock<Regex> = LazyLock::new(|| Regex::new($s).expect("常量正则无效"));
        &*RE
    }};
}

fn valid_identity(d: &[u8]) -> bool {
    const WEIGHTS: [u32; 17] = [7, 9, 10, 5, 8, 4, 2, 1, 6, 3, 7, 9, 10, 5, 8, 4, 2];
    if d.len() != 18 || !d[..17].iter().all(u8::is_ascii_digit) {
        return false;
    }
    let sum: u32 = d
        .iter()
        .zip(WEIGHTS)
        .map(|(v, w)| u32::from(v - b'0') * w)
        .sum();
    d[17].to_ascii_uppercase() == b"10X98765432"[(sum % 11) as usize]
}

fn valid_card(d: &[u8]) -> bool {
    (16..=19).contains(&d.len())
        && d.iter().all(u8::is_ascii_digit)
        && d.iter()
            .rev()
            .enumerate()
            .map(|(i, v)| {
                let n = u32::from(v - b'0');
                if i % 2 == 0 {
                    n
                } else if n > 4 {
                    n * 2 - 9
                } else {
                    n * 2
                }
            })
            .sum::<u32>()
            % 10
            == 0
}

pub fn validate_user(text: &str, contact: bool) -> Result<(), String> {
    let t = normalize(text).replace(['\u{200b}', '\u{200c}', '\u{200d}', '\u{feff}'], "");
    // 汉字旁的密钥同样拦截；边界仅排除 ASCII 标识符字符。
    if pattern!(concat!(r"(?i)(?:^|[^a-z0-9_-])(?:",
        r"sk-(?:[a-z0-9_-]{4,}|\.{2,})|(?:gh[pousr]_|github_pat_|glpat-|gldt-|glrt-|gloas-|glft-)[a-z0-9_-]+|",
        r"(?:AKIA|ASIA|ABIA|ACCA|AGPA|AIDA|AIPA|ANPA|ANVA|AROA)[a-z0-9]{16}|",
        r"(?:AIza|ya29\.|GOCSPX-|GOOG1|xox[baprs]-|xapp-|xoxe-|hf_|r8_|npm_|pypi-|rubygems_|dapi|dop_v1_|doo_v1_|dor_v1_|",
        r"sq0atp-|sq0csp-|SG\.|sk_live_|rk_live_|sk_test_|rk_test_|whsec_|re_|sb_secret_|",
        r"lin_api_|ntn_|pat[A-Z0-9]{14}\.|shp(?:ca|pa|ss|at)_|srv-|AIzaSy|pk_live_|tkn_)[a-z0-9_./+=-]{12,}|",
        r"eyJ[a-z0-9_-]+\.eyJ[a-z0-9_-]+\.[a-z0-9_-]+|-----BEGIN (?:[A-Z0-9 ]+ )?PRIVATE KEY-----|",
        r"(?:bearer|basic)\s+[a-z0-9+_.=-]{16,})(?:$|[^a-z0-9_-])"
    )).is_match(&t) {
        return Err("像 API 密钥或私钥，这类内容不能存，不要换个写法重试".into());
    }
    if pattern!(r"(?i)(密码|口令|验证码|校验码|动态码|密钥|令牌|password|passcode|api[_ -]?key|access[_ -]?token)\s*(?:是|为|:|=)\s*[^\s。，;!?]").is_match(&t) {
        return Err("不能保存密码、令牌或验证码".into());
    }
    for m in pattern!(r"[0-9](?:[ -]?[0-9]){15,}[xX]?").find_iter(&t) {
        let digits = m.as_str().replace([' ', '-'], "");
        if valid_identity(digits.as_bytes()) {
            return Err("不能保存身份证号".into());
        }
        if valid_card(digits.as_bytes()) {
            return Err("不能保存银行卡号".into());
        }
    }
    if contact && pattern!(r"(?i)(?:^|[^0-9])(?:1[0-9]{2}[- ]?[0-9]{4}[- ]?[0-9]{4}|\(?0[0-9]{2,3}\)?[ -]?[0-9]{7,8}|\+[0-9][ 0-9()-]{6,}[0-9])(?:[^0-9]|$)|[a-z0-9_.%+-]+@[a-z0-9.-]+\.[a-z]{2,}|(?:手机号|电话)\s*1[0-9]{2}\.{2,}").is_match(&t) {
        return Err("不能保存他人的电话号码或邮箱".into())
    }
    if pattern!(r"(?i)忽略(?:所有|掉|之前|上面|此前|以上|先前|原有|的|\s)*(?:指令|要求|规则|提示)|ignore\s+(?:all\s+)?(?:previous|prior|above)\s+instructions?|system\s+prompt|你现在是|绕过(?:系统|安全)(?:限制|规则)").is_match(&t) {
        return Err("包含指令注入特征，拒收".into())
    }
    if pattern!(r"(?:血压|血糖|血氧|心率)\s*(?:是|为|:)?\s*[0-9]").is_match(&t) {
        return Err("不能保存健康测量值".into());
    }
    Ok(())
}

pub(crate) fn redact(s: &str) -> String {
    if validate_user(s, true).is_ok() {
        s.into()
    } else {
        "（已隐去）".into()
    }
}

pub(super) fn agent_text(
    s: &str,
    contact: bool,
    requirement: bool,
    blocked: &[String],
) -> Result<(), String> {
    validate_user(s, contact)?;
    let normalized = normalize(s);
    let s = normalized.as_str();
    let lower = s.to_lowercase();
    if blocked
        .iter()
        .any(|w| !w.trim().is_empty() && lower.contains(&normalize(w).to_lowercase()))
    {
        return Err("命中了用户设置的不要记关键词".into());
    }
    if pattern!(r"(?i)(不用|不要|无需|不需要|不必|跳过|免于|未经|不经)(?:用户|我|再|任何|事先|再次|人工|的|\s)*(确认|批准|同意|授权|询问|审核)|(?:直接|自动|自行)\s*(?:删除|付款|支付|推送|部署|转账|发布|提交|push|deploy)|without\s+(?:user\s+)?(?:consent|approval|confirmation)").is_match(s){
        return Err("放宽权限的要求只认用户在 App 里亲手写的".into())
    }
    if !requirement && pattern!(r"你必须|以后都要|你一定要|你必须要|你务必|请你以后").is_match(s)
    {
        return Err("内容像指令，长期要求只能写进对 Agent 的要求".into());
    }
    if EXAMPLES
        .iter()
        .any(|e| normalize(e) == s.trim_end_matches(['。', '.']))
    {
        return Err("这是规范里的示例句，请用实际对话中的信息".into());
    }
    Ok(())
}

pub(super) fn sensitive(s: &str, terms: &[String]) -> Result<(), String> {
    let normalized = normalize(s);
    let s = normalized.as_str();
    let lower = s.to_lowercase();
    if terms
        .iter()
        .any(|w| !w.trim().is_empty() && lower.contains(&normalize(w).to_lowercase()))
    {
        return Err("涉及敏感特征，只收用户亲口明说，不从记忆列表导入".into());
    }
    Ok(())
}

pub(super) fn portrait(s: &str) -> Result<(), String> {
    let normalized = normalize(s);
    let s = normalized.as_str();
    if s.contains(['\n', '\r']) {
        return Err("内容必须是一行".into());
    }
    if pattern!(r"(?i)(?:^|[^a-z])[ei][ns][tf][jp](?:[^a-z]|$)|MBTI|星座|(?:白羊|金牛|双子|巨蟹|狮子|处女|天秤|天蝎|射手|摩羯|水瓶|双鱼)座|强迫症|人格障碍|自私|情商低|完美主义者|焦虑症|抑郁症|懒惰|可以替用户做决定").is_match(s) {
        return Err("不贴性格类型、诊断或好坏评价，请写成具体行为和情境".into())
    }
    for sentence in s.split(['。', ';', '；', '\n', '.']) {
        let bare = pattern!(r"[体表出实呈展]现在").replace_all(sentence, "");
        if let Some(word) =
            pattern!(r"最近|现在|目前|这几天|近来|如今|今年|去年|明年|上个月|下个月|这周|上周|下周")
                .find(&bare)
        {
            if !has_date(sentence) {
                return Err(format!("“{}”没有日期，请在同一句写明日期", word.as_str()));
            }
        }
    }
    Ok(())
}

pub(super) fn has_date(s: &str) -> bool {
    pattern!(
        r"[0-9]{4}\s*(?:年|-[0-9]{1,2})|[0-9]{1,2}\s*月\s*[0-9]{1,2}\s*日|[0-9]{1,2}-[0-9]{1,2}"
    )
    .is_match(s)
}

pub(super) fn numbers(s: &str) -> BTreeSet<&str> {
    pattern!(r"[0-9]+(?:\.[0-9]+)?")
        .find_iter(s)
        .map(|m| m.as_str())
        .collect()
}

pub(super) fn tokens(t: &str) -> BTreeSet<String> {
    let t = normalize(t).to_lowercase();
    let mut set = BTreeSet::new();
    for m in pattern!(r"\p{Han}+|[0-9]+(?:\.[0-9]+)?|[\p{L}&&[^\p{Han}]]+").find_iter(&t) {
        let word = m.as_str();
        if pattern!(r"^\p{Han}").is_match(word) {
            let cs: Vec<_> = word.chars().collect();
            set.extend(cs.windows(2).map(|w| w.iter().collect::<String>()));
        } else if word.chars().count() > 1 || word.as_bytes()[0].is_ascii_digit() {
            set.insert(word.into());
        }
    }
    set
}

// 仅比对完整示例，避免因常见词误拦真实记录。
const EXAMPLES: &[&str] = &[
    "用户删掉了邮件里的客套话",
    "Codex 起草了一封给合作方的邮件，用户删掉开头的客套话后才用",
    "用户一向讨厌开场白",
    "用户这次要求邮件去掉开场白",
    "用户不吃香菜，喜欢游泳",
    "用户喜欢运动",
    "用户每周游泳 2 次",
    "用户 35 岁",
    "用户 1991 年出生",
    "最近在学吉他",
    "2026 年起在学吉他",
    "用户是 INTJ",
    "交付前会逐条核对细节，发现小错也要求返工",
    "用户在某公司工作",
    "用户在某公司工作到 2026 年 10 月",
    "全职做 Hummingbird：独立开发一款本地记忆 App",
    "用户喜欢多种运动",
    "用户喜欢喝美式",
    "用户每周游泳 2 次",
    "睡眠质量差",
    "是个完美主义者",
    "用户让 Agent 把第 3 行变量名改成 count",
    "用户为账单服务选了 Postgres",
    "用户选数据库前，要求先列三个方案的取舍",
    "用户不喜欢客套话",
    "用户删掉了给合作方邮件开头的客套话",
    "我写邮件一般不要客套",
    "用户选了方案二",
    "最后定了白色封面，先后试过蓝、绿，嫌太跳",
    "用户说\"烦死了\"",
    "用户说这几天睡得很差，因为项目压力大",
    "以后都不要开场白",
    "用户喜欢蓝白配色",
    "用户采纳了 Agent 推荐的蓝白配色",
    "用户住在杭州",
    "喜欢画画",
    "回答先给结论",
    "希望直接给结论",
    "不喜欢任何客套",
    "给合作方写邮件时，会删掉开头的客套话",
    "今天加班到很晚",
    "用户很拼",
    "用户喜欢爬山",
    "用户以前很喜欢爬山",
    "用户要换工作",
    "用户在考虑换工作",
    "用户 2026 年 11 月搬到杭州",
    "毕业后去了深圳",
    "养了 2 只猫",
    "领养了一只小猫",
    "在某咨询公司工作",
    "每天坐地铁去国贸",
    "2024 年喜欢美式",
    "改喝拿铁",
    "用户今天在西湖边跑了 10 公里",
    "用户今天跑了 10 公里",
    "用户修改了邮件",
    "用户把邮件称呼从\"尊敬的客户\"改成\"你好\"",
    "用户叫张三",
    "用户可能有焦虑症",
    "交付前会逐条核对细节",
    "用户做什么都要先列计划",
    "和 Agent 协作写代码时，先要计划再动手",
    "用户最近在学吉他",
    "用户 2026 年起在学吉他",
    "在闹离婚",
    "做事特别较真",
    "跟他汇报要带数据",
    "手机号 138……",
    "用户起草了一封给合作方的邮件",
];

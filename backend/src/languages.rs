//! Only catalog display terms can leave the service. In particular this is
//! not a general-purpose proxy, and the browser cannot write translations.
use crate::*;
use std::collections::{BTreeSet, HashSet};
use std::sync::{LazyLock, RwLock};
use tokio::sync::Mutex;

static WORD: LazyLock<regex::Regex> =
    LazyLock::new(|| regex::Regex::new(r"[㐀-䶿一-鿿]{1,120}").unwrap());
// Image / option labels are returned separately. Remember them on delivery
// so translating a selector never issues another supplier request.
static OPTIONS: LazyLock<RwLock<HashSet<String>>> = LazyLock::new(Default::default);
static WRITERS: [Mutex<()>; 9] = [const { Mutex::const_new(()) }; 9];
const TARGETS: [(&str, &str); 9] = [
    ("zh-tw", "zh-Hant"), ("en", "en"), ("ko", "ko"), ("jp", "ja"),
    ("fr", "fr"), ("it", "it"), ("de", "de"), ("ru", "ru"), ("vi", "vi"),
];

fn collect(value: &V, out: &mut HashSet<String>) {
    match value {
        V::Array(values) => values.iter().for_each(|v| collect(v, out)),
        V::Object(fields) => {
            for (key, v) in fields {
                match key.as_str() {
                    "name" | "title" | "category" | "group" | "spec" | "description" |
                    "region" | "line" | "machine" | "label" | "unit" | "cpuLabel" | "networkTags" => {
                        let mut add = |s: &str| {
                            for m in WORD.find_iter(s) {
                                out.insert(m.as_str().to_owned());
                            }
                        };
                        if let Some(s) = v.as_str() { add(s); }
                        if let Some(a) = v.as_array() {
                            a.iter().filter_map(V::as_str).for_each(add);
                        }
                    }
                    "hardware" | "dataDiskRates" | "diskRates" | "ipRates" | "packs" |
                    "options" | "periods" | "values" => collect(v, out),
                    _ => {}
                }
            }
        }
        _ => {}
    }
}

pub fn remember_options(options: &V) {
    let mut terms = HashSet::new();
    collect(options, &mut terms);
    let mut set = OPTIONS.write().unwrap_or_else(|e| e.into_inner());
    if set.len() + terms.len() > 8192 { set.clear(); }
    set.extend(terms.into_iter().take(8192));
}

fn requested(request: &V) -> Result<BTreeSet<&str>> {
    let words = request["terms"].as_array().filter(|w| (1..=64).contains(&w.len()))
        .ok_or_else(|| bad("参数无效"))?;
    words.iter().map(|w| w.as_str().filter(|s| WORD.find(s).is_some_and(|m| m.as_str() == *s))
        .ok_or_else(|| bad("参数无效"))).collect()
}

fn parse_batch<'a>(words: &[&'a str], result: &V, target: &str) -> Vec<(&'a str, String)> {
    let Some(rows) = result.as_array().filter(|a| a.len() == words.len()) else { return vec![] };
    words.iter().zip(rows).filter_map(|(&src, row)| {
        let v = &row["translations"][0];
        let text = st(v, "text").trim();
        if !st(v, "to").eq_ignore_ascii_case(target) || text.is_empty()
            || text.len() > 2048 || text.contains(['<','>']) || text.chars().any(char::is_control)
            || (target != "ja" && target != "zh-Hant" && WORD.is_match(text)) {
            return None;
        }
        Some((src, text.to_owned()))
    }).collect()
}

async fn translate(words: &[&str], target: &str) -> Result<V> {
    let client = reqwest::Client::builder().user_agent("RustIDCCatalog/1.0").timeout(Duration::from_secs(8))
        .redirect(reqwest::redirect::Policy::none()).build()?;
    let mut res = client.post("https://edge.microsoft.com/translate/translatetext")
        .query(&[("from","zh-CHS"),("to",target),("isEnterpriseClient","false")])
        .json(words).send().await?.error_for_status()?;
    let mut data = vec![];
    while let Some(chunk) = res.chunk().await? {
        anyhow::ensure!(data.len() + chunk.len() <= 512 * 1024);
        data.extend_from_slice(&chunk);
    }
    Ok(serde_json::from_slice(&data)?)
}

pub async fn dictionary(s: &App, locale: &str, request: &V, admin: bool) -> Result<Response> {
    let locale=if locale=="hk" {"zh-tw"}else{locale};
    let (index, &(_, target)) = TARGETS.iter().enumerate()
        .find(|(_, (key, _))| *key == locale).ok_or_else(missing)?;
    let terms = requested(request)?;
    auth::limit("catalog-translation")?;
    let _guard = WRITERS[index].try_lock().map_err(|_| fail(429,"BUSY","请稍后重试"))?;
    // Check membership even on a cache hit. Unpublished product names are
    // accessible only via the authenticated admin route.
    let mut allowed = HashSet::new();
    for offer in market::offers(s, admin).await? { collect(&offer, &mut allowed); }
    if admin {
        collect(&rain::summary(s).await?["items"], &mut allowed);
        collect(&setting(&s.db, s.catalog_key).await?["items"], &mut allowed);
    }
    let approved: Vec<_> = {
        let options = OPTIONS.read().unwrap_or_else(|e| e.into_inner());
        terms.into_iter().filter(|w| allowed.contains(*w) || options.contains(*w)).collect()
    };
    let key = format!("i18n.catalog.v1.{locale}");
    let mut cache = setting(&s.db, &key).await?;
    let missing: Vec<_> = approved.iter().copied().filter(|w| !cache[*w].is_string()).collect();
    if !missing.is_empty() {
        // Fail open for display only. Do not persist a failed translation or
        // hold a database transaction while contacting the translation service.
        if let Ok(rows) = translate(&missing, target).await {
            let entries = parse_batch(&missing, &rows, target);
            if !entries.is_empty() {
                if cache.as_object().is_some_and(|m| m.len() > 16000) { cache = json!({}); }
                for (src, text) in entries { cache[src] = V::String(text); }
                let mut tx = s.db.begin().await?;
                save(&mut tx, &key, &cache).await?;
                tx.commit().await?;
            }
        }
    }
    let mut out = json!({});
    for word in approved {
        if cache[word].is_string() { out[word] = cache[word].clone(); }
    }
    Ok(Json(out).into_response())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_display_fields_are_eligible() {
        let mut words = HashSet::new();
        collect(&json!({"name":"深圳 BGP","options":[{"values":[{"id":"标识","label":"高防 IP"}]}],
            "networkTags":["三网"],"account":{"name":"顾客"},"note":"备注","password":"密码","price":150}), &mut words);
        assert_eq!(words, HashSet::from(["深圳".into(),"高防".into(),"三网".into()]));
        for term in ["", "任意文本:123", "id","示例@example.com","/en/"] {
            assert!(requested(&json!({"terms":[term]})).is_err());
        }
    }
    #[test]
    fn partial_batches_never_shift_or_cache_bad_translations() {
        let rows=json!([{"translations":[{"to":"en","text":"Cloud"}]},
                        {"translations":[{"to":"en","text":"<script>"}]}]);
        assert!(parse_batch(&["云"], &rows, "en").is_empty());
        assert!(parse_batch(&["云","高防"], &rows, "ja").is_empty());
        assert_eq!(parse_batch(&["云","高防"], &rows, "en"),vec![("云","Cloud".to_owned())]);
    }
}

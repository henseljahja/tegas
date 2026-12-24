use std::collections::BTreeSet;

use tegas_core::json::Json;
use tegas_core::profile::Profile;

use crate::context::{self, Format, Global, Outcome};

pub fn run(global: &Global) -> Result<Outcome, String> {
    let mut ids: BTreeSet<String> = tegas_core::BUILTIN_PROFILES
        .iter()
        .map(|p| p.0.to_string())
        .collect();
    if let Some(dir) = &global.profile_dir {
        let fail = |e: std::io::Error| format!("cannot read {}: {e}", dir.display());
        for entry in std::fs::read_dir(dir).map_err(fail)? {
            let name = entry.map_err(fail)?.file_name();
            let id = name.to_str().and_then(|n| n.strip_suffix(".json"));
            if let Some(id) = id.filter(|id| id.contains('@')) {
                ids.insert(id.to_string());
            }
        }
    }
    let mut wrong = false;
    let mut out = String::new();
    let mut list = Vec::new();
    for id in ids {
        let Some(bytes) = global.profile(&id) else {
            continue;
        };
        let (title, released, error) = match Profile::parse(&id, &bytes) {
            Ok(p) => (p.title, p.released, None),
            Err(why) => (String::new(), false, Some(why)),
        };
        wrong |= error.is_some();
        match error {
            Some(why) => out.push_str(&format!("{id:<20} wrong: {why}\n")),
            None => {
                let kind = if released { "released" } else { "custom" };
                out.push_str(&format!("{id:<20} {kind:<9} {title}\n"));
            }
        }
        list.push(Json::Object(vec![
            ("name".into(), Json::str(id)),
            ("title".into(), Json::str(title)),
            ("released".into(), Json::Bool(released)),
            ("error".into(), error.map_or(Json::Null, Json::str)),
        ]));
    }
    if global.format == Format::Json {
        out = format!("{}\n", Json::Array(list).to_pretty());
    }
    context::print(&out)?;
    Ok(if wrong {
        Outcome::Wrong
    } else {
        Outcome::Right
    })
}

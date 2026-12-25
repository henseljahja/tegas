use std::collections::BTreeSet;
use std::path::Path;

use tegas_core::json::Json;
use tegas_core::profile::Profile;

use crate::context::{self, Format, Global, Outcome};

pub fn run(global: &Global) -> Result<Outcome, String> {
    list(
        global,
        tegas_core::BUILTIN_PROFILES,
        global.profile_dir.as_deref(),
        None,
        |id| {
            let bytes = global.profile(id)?;
            Some(match Profile::parse(id, &bytes) {
                Ok(p) => Ok((p.title, p.released)),
                Err(why) => Err(why.to_string()),
            })
        },
    )
}

/// Lists the built-in files and those of your folder, by `name@version`.
/// `read` gives the title and whether the file is a released one, or why it is
/// wrong. With `default`, the list says which one that is.
pub fn list(
    global: &Global,
    builtin: &[(&str, &[u8])],
    dir: Option<&Path>,
    default: Option<&str>,
    read: impl Fn(&str) -> Option<Result<(String, bool), String>>,
) -> Result<Outcome, String> {
    let mut ids: BTreeSet<String> = builtin.iter().map(|p| p.0.to_string()).collect();
    if let Some(dir) = dir {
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
        let Some(found) = read(&id) else {
            continue;
        };
        let (title, released, error) = match found {
            Ok((title, released)) => (title, released, None),
            Err(why) => (String::new(), false, Some(why)),
        };
        wrong |= error.is_some();
        let is_default = default == Some(id.as_str());
        match &error {
            Some(why) => out.push_str(&format!("{id:<20} wrong: {why}\n")),
            None => {
                let kind = if released { "released" } else { "custom" };
                let mark = if is_default { " (default)" } else { "" };
                out.push_str(&format!("{id:<20} {kind:<9} {title}{mark}\n"));
            }
        }
        let mut members = vec![
            ("name".into(), Json::str(id)),
            ("title".into(), Json::str(title)),
            ("released".into(), Json::Bool(released)),
        ];
        if default.is_some() {
            members.push(("default".into(), Json::Bool(is_default)));
        }
        members.push(("error".into(), error.map_or(Json::Null, Json::str)));
        list.push(Json::Object(members));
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

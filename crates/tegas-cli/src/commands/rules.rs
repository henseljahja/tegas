use tegas_core::diag::RULES;
use tegas_core::json::Json;

use crate::context::{self, Format, Global, Outcome};

pub fn run(global: &Global) -> Result<Outcome, String> {
    let out = match global.format {
        Format::Json => {
            let rules = RULES
                .iter()
                .map(|(code, name, advice)| {
                    Json::Object(vec![
                        ("code".into(), Json::str(format!("T{code}"))),
                        ("name".into(), Json::str(*name)),
                        ("advice".into(), Json::str(*advice)),
                    ])
                })
                .collect();
            format!("{}\n", Json::Array(rules).to_pretty())
        }
        Format::Text => RULES
            .iter()
            .map(|(code, name, advice)| format!("T{code}  {name:<24} {advice}\n"))
            .collect(),
    };
    context::print(&out)?;
    Ok(Outcome::Right)
}

use tegas_theme::Theme;

use crate::commands::profiles::list;
use crate::context::{Global, Outcome};

pub fn run(global: &Global) -> Result<Outcome, String> {
    list(
        global,
        tegas_theme::BUILTIN_THEMES,
        global.theme_dir.as_deref(),
        Some(tegas_theme::DEFAULT_THEME),
        |id| {
            let bytes = global.theme(id)?;
            Some(match Theme::parse(id, &bytes) {
                Ok(t) => Ok((t.title, t.released)),
                Err(why) => Err(why.to_string()),
            })
        },
    )
}

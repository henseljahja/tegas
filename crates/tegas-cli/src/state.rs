//! What belongs to the person who runs the command: the trusted list, the key
//! list and the login settings, and the safe writing of files.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use tegas_core::json::Json;
use tegas_seal::{KeyList, TrustedList};

use crate::context::{read_limited, Global};

/// The largest list or settings file that is read.
const MAX_LIST: usize = 4_194_304;

pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|d| i64::try_from(d.as_secs()).ok())
        .unwrap_or(0)
}

/// Refuses an existing file unless `--force` was given.
pub fn may_write(path: &Path, force: bool) -> Result<(), String> {
    if !force && fs::symlink_metadata(path).is_ok() {
        return Err(format!(
            "{} is already there. Give another name, or use --force to replace it",
            path.display()
        ));
    }
    Ok(())
}

/// Writes the whole file or nothing: to a new file beside it, then moved into
/// place.
pub fn write(path: &Path, bytes: &[u8], force: bool) -> Result<(), String> {
    may_write(path, force)?;
    let fail = |e: std::io::Error| format!("cannot write {}: {e}", path.display());
    let folder = match path.parent().filter(|p| !p.as_os_str().is_empty()) {
        Some(parent) => parent,
        None => Path::new("."),
    };
    let mut random = [0u8; 8];
    getrandom::fill(&mut random).map_err(|e| format!("no random numbers: {e}"))?;
    let temp = folder.join(format!(".tegas-{:016x}.tmp", u64::from_le_bytes(random)));
    let result = (|| {
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        if force {
            return fs::rename(&temp, path);
        }
        // A hard link never replaces a file that appeared in the meantime.
        match fs::hard_link(&temp, path) {
            Err(e) if e.kind() == std::io::ErrorKind::Unsupported => fs::rename(&temp, path),
            other => other,
        }
    })();
    let _ = fs::remove_file(&temp);
    result.map_err(fail)
}

/// The settings for logins, from `config.json`.
#[derive(Default)]
pub struct Config {
    /// The app registration to use, by issuer.
    pub client_ids: Vec<(String, String)>,
    pub redirect_host: Option<String>,
    pub redirect_port: Option<u16>,
    pub browser: Option<String>,
}

impl Config {
    fn parse(bytes: &[u8]) -> Result<Config, String> {
        let text = std::str::from_utf8(bytes).map_err(|_| "it is not UTF-8")?;
        let Json::Object(members) = tegas_core::json::parse(text, 8)? else {
            return Err("it is not a JSON object".into());
        };
        let mut config = Config::default();
        for (name, value) in members {
            let wrong = || format!("`{name}` has a wrong value");
            match (name.as_str(), &value) {
                ("client-ids", Json::Object(ids)) => {
                    for (issuer, id) in ids {
                        let id = id.as_str().ok_or_else(wrong)?;
                        config.client_ids.push((issuer.clone(), id.into()));
                    }
                }
                ("redirect-host", Json::String(host))
                    if host == "127.0.0.1" || host == "localhost" =>
                {
                    config.redirect_host = Some(host.clone());
                }
                ("redirect-port", Json::Number(n)) => {
                    config.redirect_port = Some(n.parse().map_err(|_| wrong())?);
                }
                ("browser", Json::String(program)) => config.browser = Some(program.clone()),
                ("client-ids" | "redirect-host" | "redirect-port" | "browser", _) => {
                    return Err(wrong())
                }
                _ => return Err(format!("`{name}` is not a setting")),
            }
        }
        Ok(config)
    }
}

impl Global {
    pub fn home(&self) -> Result<PathBuf, String> {
        if let Some(home) = &self.home {
            return Ok(home.clone());
        }
        let set = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty());
        set("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| set("HOME").map(|h| PathBuf::from(h).join(".config")))
            .or_else(|| set("APPDATA").map(PathBuf::from))
            .map(|base| base.join("tegas"))
            .ok_or_else(|| "no home folder is known. Use --home DIR".to_string())
    }

    fn own(&self, flag: &Option<PathBuf>, name: &str) -> Result<PathBuf, String> {
        match flag {
            Some(path) => Ok(path.clone()),
            None => Ok(self.home()?.join(name)),
        }
    }

    /// The bytes of one of your files. A missing default file is `None`; a
    /// missing file that you named is an error.
    fn load(&self, flag: &Option<PathBuf>, name: &str) -> Result<Option<Vec<u8>>, String> {
        let path = self.own(flag, name)?;
        if flag.is_none() && !path.exists() {
            return Ok(None);
        }
        read_limited(&path, MAX_LIST).map(Some)
    }

    pub fn trusted_list(&self) -> Result<TrustedList, String> {
        match self.load(&self.trusted, "trusted.json")? {
            Some(bytes) => TrustedList::parse(&bytes).map_err(|p| p.to_string()),
            None => Ok(TrustedList::built_in()),
        }
    }

    pub fn key_list(&self) -> Result<KeyList, String> {
        match self.load(&self.keys, "keys.json")? {
            Some(bytes) => KeyList::parse(&bytes).map_err(|p| p.to_string()),
            None => Ok(KeyList::default()),
        }
    }

    pub fn config(&self) -> Result<Config, String> {
        match self.load(&self.config, "config.json")? {
            Some(bytes) => Config::parse(&bytes)
                .map_err(|why| format!("the settings file cannot be used: {why}")),
            None => Ok(Config::default()),
        }
    }

    /// Replaces one of your lists.
    fn save(&self, flag: &Option<PathBuf>, name: &str, bytes: &[u8]) -> Result<(), String> {
        let path = self.own(flag, name)?;
        if let Some(folder) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            fs::create_dir_all(folder)
                .map_err(|e| format!("cannot make {}: {e}", folder.display()))?;
        }
        write(&path, bytes, true)
    }

    pub fn save_trusted(&self, list: &TrustedList) -> Result<(), String> {
        self.save(&self.trusted, "trusted.json", &list.to_bytes())
    }

    pub fn save_keys(&self, list: &KeyList) -> Result<(), String> {
        self.save(&self.keys, "keys.json", &list.to_bytes())
    }
}

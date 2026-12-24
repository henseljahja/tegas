//! Strict JSON: section 1.1 of `spec/SEAL.md`.

use tegas_core::json::{self, Json};

pub const MAX_DEPTH: usize = 16;
const MAX_INT: u64 = 9_007_199_254_740_991;

pub fn parse(bytes: &[u8]) -> Result<Json, String> {
    let text = std::str::from_utf8(bytes).map_err(|_| "it is not UTF-8")?;
    json::parse(text, MAX_DEPTH).map_err(String::from)
}

/// Reads the members of one object. Each must be asked for once, by `get`,
/// and `end` fails if one is left over.
pub struct Reader<'a> {
    members: &'a [(String, Json)],
    used: usize,
}

type R<T> = Result<T, String>;

impl<'a> Reader<'a> {
    pub fn new(json: &'a Json) -> R<Reader<'a>> {
        match json {
            Json::Object(members) => Ok(Reader { members, used: 0 }),
            _ => Err("an object is expected".into()),
        }
    }

    pub fn get(&mut self, name: &str) -> R<&'a Json> {
        let found = self.members.iter().find(|m| m.0 == name);
        self.used += 1;
        found
            .map(|m| &m.1)
            .ok_or_else(|| format!("the member `{name}` is missing"))
    }

    pub fn text(&mut self, name: &str) -> R<&'a str> {
        self.get(name)?
            .as_str()
            .ok_or_else(|| format!("`{name}` must be a text"))
    }

    pub fn text_or_null(&mut self, name: &str) -> R<Option<&'a str>> {
        match self.get(name)? {
            Json::Null => Ok(None),
            Json::String(s) => Ok(Some(s)),
            _ => Err(format!("`{name}` must be a text or null")),
        }
    }

    pub fn int(&mut self, name: &str) -> R<u64> {
        int(self.get(name)?).ok_or_else(|| format!("`{name}` must be a whole number"))
    }

    pub fn list(&mut self, name: &str) -> R<&'a [Json]> {
        match self.get(name)? {
            Json::Array(items) => Ok(items),
            _ => Err(format!("`{name}` must be a list")),
        }
    }

    pub fn texts(&mut self, name: &str) -> R<Vec<String>> {
        self.list(name)?
            .iter()
            .map(|j| j.as_str().map(String::from))
            .collect::<Option<_>>()
            .ok_or_else(|| format!("`{name}` must be a list of texts"))
    }

    pub fn end(self) -> R<()> {
        if self.used == self.members.len() {
            Ok(())
        } else {
            Err("there is a member that this version does not know".into())
        }
    }
}

/// A whole number from 0, in its one spelling.
pub fn int(json: &Json) -> Option<u64> {
    match json {
        Json::Number(n) => n
            .parse()
            .ok()
            .filter(|v: &u64| *v <= MAX_INT && v.to_string() == *n),
        _ => None,
    }
}

pub fn object<const N: usize>(members: [(&str, Json); N]) -> Json {
    Json::Object(members.map(|(k, v)| (k.to_string(), v)).to_vec())
}

pub fn opt(text: Option<&str>) -> Json {
    text.map_or(Json::Null, Json::str)
}

pub fn texts<S: AsRef<str>>(list: &[S]) -> Json {
    Json::Array(list.iter().map(|s| Json::str(s.as_ref())).collect())
}

//! Reading a request: typed members, and an error for every member that the
//! operation does not know.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashSet};

use base64::{engine::general_purpose::STANDARD, Engine as _};
use tegas_core::json::Json;

pub struct Request {
    members: Vec<(String, Json)>,
    seen: RefCell<HashSet<&'static str>>,
}

pub fn encode(bytes: &[u8]) -> String {
    STANDARD.encode(bytes)
}

fn decode(value: &Json, name: &str) -> Result<Vec<u8>, String> {
    value
        .as_str()
        .and_then(|text| STANDARD.decode(text).ok())
        .ok_or_else(|| format!("`{name}` must be base64 text"))
}

impl Request {
    pub fn parse(text: &str) -> Result<Request, String> {
        if text.len() > crate::MAX_REQUEST {
            return Err("the request is too large".into());
        }
        match tegas_core::json::parse(text, 8) {
            Ok(Json::Object(members)) => Ok(Request {
                members,
                seen: RefCell::default(),
            }),
            Ok(_) => Err("the request is not a JSON object".into()),
            Err(why) => Err(format!("the request is not JSON: {why}")),
        }
    }

    fn get(&self, name: &'static str) -> Option<&Json> {
        self.seen.borrow_mut().insert(name);
        self.members
            .iter()
            .find(|m| m.0 == name)
            .map(|m| &m.1)
            .filter(|v| **v != Json::Null)
    }

    /// Call after all members were read.
    pub fn done(&self) -> Result<(), String> {
        let seen = self.seen.borrow();
        match self.members.iter().find(|m| !seen.contains(m.0.as_str())) {
            Some(m) => Err(format!("`{}` is not a member of this request", m.0)),
            None => Ok(()),
        }
    }

    pub fn text(&self, name: &'static str) -> Result<Option<&str>, String> {
        self.get(name)
            .map(|v| v.as_str().ok_or_else(|| format!("`{name}` must be text")))
            .transpose()
    }

    pub fn need_text(&self, name: &'static str) -> Result<&str, String> {
        self.text(name)?
            .ok_or_else(|| format!("`{name}` is missing"))
    }

    pub fn flag(&self, name: &'static str, default: bool) -> Result<bool, String> {
        match self.get(name) {
            None => Ok(default),
            Some(Json::Bool(b)) => Ok(*b),
            Some(_) => Err(format!("`{name}` must be true or false")),
        }
    }

    pub fn integer(&self, name: &'static str) -> Result<Option<i64>, String> {
        match self.get(name) {
            None => Ok(None),
            Some(Json::Number(n)) => n
                .parse()
                .map(Some)
                .map_err(|_| format!("`{name}` must be a whole number")),
            Some(_) => Err(format!("`{name}` must be a whole number")),
        }
    }

    pub fn list(&self, name: &'static str) -> Result<&[Json], String> {
        match self.get(name) {
            None => Ok(&[]),
            Some(Json::Array(items)) => Ok(items),
            Some(_) => Err(format!("`{name}` must be a list")),
        }
    }

    pub fn texts(&self, name: &'static str) -> Result<Vec<&str>, String> {
        self.list(name)?
            .iter()
            .map(|v| v.as_str().ok_or_else(|| format!("`{name}` must hold text")))
            .collect()
    }

    pub fn bytes(&self, name: &'static str) -> Result<Option<Vec<u8>>, String> {
        self.get(name).map(|v| decode(v, name)).transpose()
    }

    pub fn need_bytes(&self, name: &'static str) -> Result<Vec<u8>, String> {
        self.bytes(name)?
            .ok_or_else(|| format!("`{name}` is missing"))
    }

    /// An object of name to base64.
    pub fn files(&self, name: &'static str) -> Result<BTreeMap<String, Vec<u8>>, String> {
        match self.get(name) {
            None => Ok(BTreeMap::new()),
            Some(Json::Object(members)) => members
                .iter()
                .map(|(key, value)| Ok((key.clone(), decode(value, name)?)))
                .collect(),
            Some(_) => Err(format!("`{name}` must be an object")),
        }
    }

    pub fn object(&self, name: &'static str) -> Option<&Json> {
        self.get(name)
    }
}

/// A list of base64 values inside another object.
pub fn decode_list(value: Option<&Json>, name: &str) -> Result<Vec<Vec<u8>>, String> {
    match value {
        None | Some(Json::Null) => Ok(Vec::new()),
        Some(Json::Array(items)) => items.iter().map(|v| decode(v, name)).collect(),
        Some(_) => Err(format!("`{name}` must be a list")),
    }
}

/// A member of an item in a list.
pub fn member(item: &Json, name: &str) -> Result<Vec<u8>, String> {
    item.get(name)
        .ok_or_else(|| format!("`{name}` is missing"))
        .and_then(|v| decode(v, name))
}

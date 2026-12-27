//! The servers of a file of MCP servers taken out of it, as an agent reads
//! them: the top `mcpServers` and each project's, whatever else the file
//! holds and of whatever kind (what is not an object holds no servers, as
//! for the agent). Only what leads to the servers is looked at, so a large
//! `.claude.json` is never held whole. A key written twice on the way to a
//! server is an error: which of the two an agent takes is not sure.

use std::collections::{BTreeMap, HashSet};
use std::fmt;

use serde::de::{self, Deserializer, IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde_json::{Map, Value};

/// The servers a file holds: its own, and each project's by its folder.
#[derive(Debug, Default, PartialEq)]
pub struct Found {
    pub own: Option<Value>,
    pub projects: BTreeMap<String, Value>,
    /// Its own stand with nothing around them.
    pub is_bare: bool,
    /// It holds more than its own servers.
    pub beside: bool,
}

impl Found {
    /// Whether it holds nothing at all, no server either.
    pub fn is_empty(&self) -> bool {
        let none = |servers: &Value| servers.as_object().is_some_and(Map::is_empty);
        !self.beside && self.projects.is_empty() && self.own.as_ref().is_none_or(none)
    }
}

/// The servers `bytes` hold; an error where they are not JSON whose top is
/// an object, or a key on the way to a server is written twice.
pub fn servers(bytes: &[u8]) -> serde_json::Result<Found> {
    let mut reader = serde_json::Deserializer::from_slice(bytes);
    let found = reader.deserialize_any(Top)?;
    reader.end()?;
    Ok(found)
}

/// The same, or, where `bytes` hold no `mcpServers`, what they hold at
/// their top that is a server: a plugin's file may list them bare.
pub fn servers_or_bare(bytes: &[u8]) -> serde_json::Result<Found> {
    let found = servers(bytes)?;
    if found.own.is_some() {
        return Ok(found);
    }
    let Strict(Value::Object(all)) = serde_json::from_slice(bytes)? else {
        return Ok(found);
    };
    let is_server = |value: &Value| {
        let mut keys = ["command"].iter().chain(&super::URLS);
        keys.any(|key| value.get(*key).is_some())
    };
    let count = all.len();
    let bare: Map<String, Value> = all.into_iter().filter(|(_, it)| is_server(it)).collect();
    let beside = bare.len() < count;
    let own = (!bare.is_empty()).then_some(Value::Object(bare));
    Ok(Found {
        is_bare: own.is_some(),
        own,
        beside,
        ..found
    })
}

/// The object `bytes` hold, each key in it once however deep; an error
/// where they hold something else.
pub fn object(bytes: &[u8]) -> serde_json::Result<Map<String, Value>> {
    match serde_json::from_slice(bytes)? {
        Strict(Value::Object(all)) => Ok(all),
        _ => Err(de::Error::custom("its top is no object")),
    }
}

/// What a key leads to, where the servers are.
trait Keys {
    /// Takes the value of `key`, or skips it.
    fn take<'de, A: MapAccess<'de>>(&mut self, key: &str, map: &mut A) -> Result<(), A::Error>;
}

/// Each key once, the value of each taken or skipped by `keys`.
fn keyed<'de, A: MapAccess<'de>>(mut map: A, keys: &mut impl Keys) -> Result<(), A::Error> {
    let mut seen = HashSet::new();
    while let Some(key) = map.next_key::<String>()? {
        if !seen.insert(key.clone()) {
            return Err(de::Error::custom(format!("{key:?} is written twice")));
        }
        keys.take(&key, &mut map)?;
    }
    Ok(())
}

struct Top;

impl Keys for Found {
    fn take<'de, A: MapAccess<'de>>(&mut self, key: &str, map: &mut A) -> Result<(), A::Error> {
        self.beside |= key != "mcpServers";
        match key {
            "mcpServers" => self.own = Some(map.next_value::<Strict>()?.0),
            "projects" => self.projects = map.next_value::<Projects>()?.0,
            _ => drop(map.next_value::<IgnoredAny>()?),
        }
        Ok(())
    }
}

impl<'de> Visitor<'de> for Top {
    type Value = Found;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("an object")
    }

    fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Found, A::Error> {
        let mut found = Found::default();
        keyed(map, &mut found)?;
        Ok(found)
    }
}

/// What is not an object, read through and taken as none.
macro_rules! none_but_objects {
    () => {
        fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
            Ok(Default::default())
        }
        fn visit_i64<E: de::Error>(self, _: i64) -> Result<Self::Value, E> {
            Ok(Default::default())
        }
        fn visit_u64<E: de::Error>(self, _: u64) -> Result<Self::Value, E> {
            Ok(Default::default())
        }
        fn visit_f64<E: de::Error>(self, _: f64) -> Result<Self::Value, E> {
            Ok(Default::default())
        }
        fn visit_str<E: de::Error>(self, _: &str) -> Result<Self::Value, E> {
            Ok(Default::default())
        }
        fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
            Ok(Default::default())
        }
        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
            while seq.next_element::<IgnoredAny>()?.is_some() {}
            Ok(Default::default())
        }
    };
}

/// Each project's servers, by its folder.
#[derive(Default)]
struct Projects(BTreeMap<String, Value>);

impl<'de> de::Deserialize<'de> for Projects {
    fn deserialize<D: Deserializer<'de>>(reader: D) -> Result<Self, D::Error> {
        reader.deserialize_any(ProjectsVisitor)
    }
}

struct ProjectsVisitor;

impl Keys for Projects {
    fn take<'de, A: MapAccess<'de>>(&mut self, key: &str, map: &mut A) -> Result<(), A::Error> {
        if let Some(servers) = map.next_value::<Project>()?.0 {
            self.0.insert(key.to_owned(), servers);
        }
        Ok(())
    }
}

impl<'de> Visitor<'de> for ProjectsVisitor {
    type Value = Projects;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("projects")
    }

    fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Projects, A::Error> {
        let mut projects = Projects::default();
        keyed(map, &mut projects)?;
        Ok(projects)
    }

    none_but_objects!();
}

/// A project's servers, where it has any.
#[derive(Default)]
struct Project(Option<Value>);

impl<'de> de::Deserialize<'de> for Project {
    fn deserialize<D: Deserializer<'de>>(reader: D) -> Result<Self, D::Error> {
        reader.deserialize_any(ProjectVisitor)
    }
}

struct ProjectVisitor;

impl Keys for Project {
    fn take<'de, A: MapAccess<'de>>(&mut self, key: &str, map: &mut A) -> Result<(), A::Error> {
        match key {
            "mcpServers" => self.0 = Some(map.next_value::<Strict>()?.0),
            _ => drop(map.next_value::<IgnoredAny>()?),
        }
        Ok(())
    }
}

impl<'de> Visitor<'de> for ProjectVisitor {
    type Value = Project;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a project")
    }

    fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Project, A::Error> {
        let mut project = Project::default();
        keyed(map, &mut project)?;
        Ok(project)
    }

    none_but_objects!();
}

/// A value read whole, every key in it once.
struct Strict(Value);

impl<'de> de::Deserialize<'de> for Strict {
    fn deserialize<D: Deserializer<'de>>(reader: D) -> Result<Self, D::Error> {
        reader.deserialize_any(StrictVisitor).map(Strict)
    }
}

struct StrictVisitor;

impl Keys for Map<String, Value> {
    fn take<'de, A: MapAccess<'de>>(&mut self, key: &str, map: &mut A) -> Result<(), A::Error> {
        self.insert(key.to_owned(), map.next_value::<Strict>()?.0);
        Ok(())
    }
}

impl<'de> Visitor<'de> for StrictVisitor {
    type Value = Value;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("JSON")
    }

    fn visit_bool<E: de::Error>(self, value: bool) -> Result<Value, E> {
        Ok(Value::Bool(value))
    }

    fn visit_i64<E: de::Error>(self, value: i64) -> Result<Value, E> {
        Ok(value.into())
    }

    fn visit_u64<E: de::Error>(self, value: u64) -> Result<Value, E> {
        Ok(value.into())
    }

    fn visit_f64<E: de::Error>(self, value: f64) -> Result<Value, E> {
        Ok(value.into())
    }

    fn visit_str<E: de::Error>(self, value: &str) -> Result<Value, E> {
        Ok(Value::String(value.to_owned()))
    }

    fn visit_string<E: de::Error>(self, value: String) -> Result<Value, E> {
        Ok(Value::String(value))
    }

    fn visit_unit<E: de::Error>(self) -> Result<Value, E> {
        Ok(Value::Null)
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Value, A::Error> {
        let mut values = Vec::new();
        while let Some(value) = seq.next_element::<Strict>()? {
            values.push(value.0);
        }
        Ok(Value::Array(values))
    }

    fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Value, A::Error> {
        let mut values = Map::new();
        keyed(map, &mut values)?;
        Ok(Value::Object(values))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_servers_are_taken_whatever_kind_the_rest_is() {
        let found = servers(br#"{"projects": 0, "mcpServers": {"a": {"command": "x"}}, "n": [1, {"a": 1, "a": 2}]}"#).unwrap();
        assert_eq!(found.own, Some(serde_json::json!({"a": {"command": "x"}})));
        assert!(found.projects.is_empty());
        let found = servers(br#"{"projects": {"/p": {"mcpServers": {"b": {}}, "h": [1]}, "/q": 3, "/r": {"x": 1}}}"#).unwrap();
        assert_eq!(found.own, None);
        assert_eq!(found.projects.keys().collect::<Vec<_>>(), ["/p"]);
    }

    #[test]
    fn a_key_written_twice_on_the_way_to_a_server_is_an_error() {
        for twice in [
            r#"{"mcpServers": {}, "mcpServers": {"a": {"command": "x"}}}"#,
            r#"{"projects": {}, "projects": {}}"#,
            r#"{"projects": {"/p": {}, "/p": {}}}"#,
            r#"{"projects": {"/p": {"mcpServers": {}, "mcpServers": {}}}}"#,
            r#"{"mcpServers": {"a": {"command": "x", "command": "y"}}}"#,
            r#"{"mcpServers": {"a": {"env": {"A": "1", "A": "2"}}}}"#,
        ] {
            assert!(servers(twice.as_bytes()).is_err(), "{twice}");
        }
    }

    #[test]
    fn what_is_not_json_or_no_object_on_top_is_an_error() {
        for broken in ["{\"mcpServers\": ", "[1]", "3", "{} {}", ""] {
            assert!(servers(broken.as_bytes()).is_err(), "{broken}");
        }
        assert_eq!(servers(b"{}").unwrap(), Found::default());
    }
}

//! The folder of a profile's GitHub login in its Claude's `settings.json`:
//! `GH_CONFIG_DIR` under `env`, which Claude gives every command it runs.
//! Only that variable is put in or taken out; every other key stays as
//! written, and a file envai cannot read is not written over.

use std::path::Path;

use anyhow::{Result, bail};
use serde_json::{Map, Value};

use super::github::CONFIG_DIR_VAR;
use super::jsonc;

const ENV: &str = "env";

/// The settings with `GH_CONFIG_DIR` naming `dir`.
pub fn with_dir(settings: &str, dir: &Path) -> Result<String> {
    let mut env = env_of(settings)?;
    let value = Value::from(dir.to_string_lossy());
    if env.get(CONFIG_DIR_VAR) == Some(&value) {
        return Ok(settings.to_owned());
    }
    env.insert(CONFIG_DIR_VAR.into(), value);
    jsonc::with_value(settings, ENV, &Value::Object(env))
}

/// The settings without `GH_CONFIG_DIR`, where it names `dir`: one the
/// person points elsewhere is theirs and stays. An `env` that leaves empty
/// goes too, while one the person left empty stays.
pub fn without_dir(settings: &str, dir: &Path) -> Result<String> {
    let mut env = env_of(settings)?;
    let ours = env.get(CONFIG_DIR_VAR).and_then(Value::as_str) == Some(&dir.to_string_lossy());
    if !ours {
        return Ok(settings.to_owned());
    }
    env.remove(CONFIG_DIR_VAR);
    match env.is_empty() {
        true => jsonc::without(settings, ENV),
        false => jsonc::with_value(settings, ENV, &Value::Object(env)),
    }
}

fn env_of(settings: &str) -> Result<Map<String, Value>> {
    let Some(text) = jsonc::text_of(settings, ENV)? else {
        return Ok(Map::new());
    };
    match serde_json::from_str(&text) {
        Ok(Value::Object(env)) => Ok(env),
        _ => bail!("the env there is not an object envai can read"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DIR: &str = "/Users/me/.config/gh-work";

    fn dir() -> &'static Path {
        Path::new(DIR)
    }

    fn parsed(text: &str) -> Value {
        serde_json::from_str(text).unwrap()
    }

    #[test]
    fn it_goes_into_an_empty_file_and_comes_out_leaving_it_empty() {
        let with = with_dir("", dir()).unwrap();
        assert_eq!(parsed(&with)["env"]["GH_CONFIG_DIR"], DIR);
        assert_eq!(parsed(&without_dir(&with, dir()).unwrap()), parsed("{}"));
    }

    #[test]
    fn other_keys_and_variables_stay() {
        let settings = "{\n    // mine\n    \"model\": \"opus\",\n    \"env\": {\"A\": \"1\"}\n}\n";
        let with = with_dir(settings, dir()).unwrap();
        assert!(with.contains("// mine"), "{with}");
        let value = parsed(&with.replace("// mine", ""));
        assert_eq!(value["model"], "opus");
        assert_eq!(value["env"]["A"], "1");
        assert_eq!(value["env"]["GH_CONFIG_DIR"], DIR);
        let without = without_dir(&with, dir()).unwrap();
        let value = parsed(&without.replace("// mine", ""));
        assert_eq!(
            value["env"],
            parsed("{\"A\": \"1\"}"),
            "the env with A stays"
        );
        assert_eq!(value["model"], "opus");
    }

    #[test]
    fn the_same_value_leaves_the_file_as_it_is() {
        let settings = "{\"env\": {\"GH_CONFIG_DIR\": \"/Users/me/.config/gh-work\"}}";
        assert_eq!(with_dir(settings, dir()).unwrap(), settings);
    }

    #[test]
    fn another_value_is_replaced_when_set() {
        let settings = "{\"env\": {\"GH_CONFIG_DIR\": \"/elsewhere\"}}";
        let with = with_dir(settings, dir()).unwrap();
        assert_eq!(parsed(&with)["env"]["GH_CONFIG_DIR"], DIR);
    }

    #[test]
    fn a_value_the_person_points_elsewhere_is_not_taken_out() {
        for settings in [
            "{\"env\": {\"GH_CONFIG_DIR\": \"/elsewhere\"}}",
            "{\"env\": {\"GH_CONFIG_DIR\": 7}}",
            "{\"env\": {\"A\": \"1\"}}",
            "{\"model\": \"opus\"}",
            "",
        ] {
            assert_eq!(without_dir(settings, dir()).unwrap(), settings);
        }
    }

    #[test]
    fn an_env_the_person_left_empty_stays() {
        let settings = "{\"env\": {}}";
        assert_eq!(without_dir(settings, dir()).unwrap(), settings);
    }

    #[test]
    fn a_file_it_cannot_read_is_refused() {
        for settings in ["{\"env\": [1]}", "{\"env\": \"x\"}", "{not json", "[1]"] {
            assert!(with_dir(settings, dir()).is_err(), "{settings}");
            assert!(without_dir(settings, dir()).is_err(), "{settings}");
        }
    }
}

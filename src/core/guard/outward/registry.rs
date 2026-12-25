//! What is put in a registry for others to install: packages and images.

use super::given::{Alone, Given};
use super::place::Place;
use super::{Kind, Outward};
use crate::core::scan::Word;

const NPM: Alone = Alone {
    letters: "rg",
    words: &[
        "dry-run",
        "force",
        "global",
        "help",
        "ignore-scripts",
        "json",
        "provenance",
        "recursive",
        "silent",
        "tolerate-republish",
        "workspaces",
        "yes",
    ],
};
const CARGO: Alone = Alone {
    letters: "nqv",
    words: &[
        "all-features",
        "allow-dirty",
        "dry-run",
        "frozen",
        "help",
        "locked",
        "offline",
        "quiet",
        "undo",
        "verbose",
        "workspace",
    ],
};
const OTHER: Alone = Alone {
    letters: "nqv",
    words: &[
        "attestations",
        "build",
        "disable-progress-bar",
        "dry-run",
        "help",
        "non-interactive",
        "quiet",
        "skip-existing",
        "verbose",
    ],
};
const IMAGES: Alone = Alone {
    letters: "aqD",
    words: &[
        "all-tags",
        "debug",
        "disable-content-trust",
        "help",
        "load",
        "pull",
        "push",
        "quiet",
        "rm",
    ],
};

pub fn of_npm(given: &[Word]) -> Option<Outward> {
    let given = Given::of(given, &NPM);
    let kind = match given.rest[..] {
        ["npm", "publish", ..] | ["publish", ..] => Kind::Publish,
        ["unpublish", ..] => Kind::Delete,
        ["deprecate", ..] | ["dist-tag", "add" | "rm", ..] => Kind::Change,
        ["access", "public", ..] | ["access", "set", "status=public", ..] => Kind::MakePublic,
        _ => return None,
    };
    published(kind, &given, given.value(&["registry"]))
}

pub fn of_cargo(given: &[Word]) -> Option<Outward> {
    let given = Given::of(given, &CARGO);
    let mut words = given.rest.iter().filter(|word| !word.starts_with('+'));
    let kind = match *words.next()? {
        "publish" => Kind::Publish,
        "yank" => Kind::Change,
        _ => return None,
    };
    published(kind, &given, given.value(&["index", "registry"]))
}

pub fn of_other(program: &str, given: &[Word]) -> Option<Outward> {
    let given = Given::of(given, &OTHER);
    let kind = match (program, given.rest.first()?) {
        ("twine", &"upload") | ("uv" | "poetry", &"publish") | ("gem", &"push") => Kind::Publish,
        ("gem", &"yank") => Kind::Delete,
        _ => return None,
    };
    let to = [
        "repository-url",
        "publish-url",
        "host",
        "repository",
        "index",
        "r",
    ];
    let to = to
        .iter()
        .find_map(|name| given.value(std::slice::from_ref(name)));
    published(kind, &given, to)
}

/// `docker push` of an image, or a build that ends with one.
pub fn of_images(given: &[Word]) -> Vec<Outward> {
    let given = Given::of(given, &IMAGES);
    let images: Vec<&str> = match given.rest[..] {
        ["compose", "push", ..] => return vec![Outward::new(Kind::Publish, None)],
        ["push", image, ..] | ["image" | "manifest", "push", image, ..] => vec![image],
        ["build", ..] | ["buildx" | "image" | "builder", "build", ..] if given.has(&["push"]) => {
            given.values(&["t", "tag"]).collect()
        }
        _ => return Vec::new(),
    };
    if given.has(&["help"]) {
        return Vec::new();
    }
    let far = images
        .into_iter()
        .filter(|image| !Place::of(image).is_near());
    far.map(|image| Outward::new(Kind::Publish, Some(untagged(image).to_owned())))
        .collect()
}

/// None where nothing is published after all, or on this computer.
fn published(kind: Kind, given: &Given, registry: Option<&str>) -> Option<Outward> {
    if given.has(&["dry-run", "n", "help"]) {
        return None;
    }
    let place = registry.map(Place::of);
    if place.as_ref().is_some_and(Place::is_near) {
        return None;
    }
    Some(Outward::new(kind, place.map(|place| place.whole())))
}

fn untagged(image: &str) -> &str {
    let image = image.split('@').next().unwrap_or(image);
    match image.rsplit_once(':') {
        Some((name, tag)) if !tag.contains('/') => name,
        _ => image,
    }
}

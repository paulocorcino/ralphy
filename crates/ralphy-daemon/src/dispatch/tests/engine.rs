use std::collections::BTreeSet;

use super::*;

/// The names in `Verb::from_query`.
fn every_name() -> BTreeSet<&'static str> {
    let source = include_str!("../verb.rs");
    let (_, arms) = source
        .split_once("match value {")
        .expect("from_query matches a name");
    let names = arms.lines().filter_map(|line| {
        let (name, _) = line.trim().strip_prefix('"')?.split_once("\" => Some(")?;
        Some(name)
    });
    names.collect()
}

#[test]
fn every_engine_verb_is_under_the_engine_name_space() {
    let names = every_name();
    assert_eq!(names.len(), Verb::ALL.len(), "every verb has one name");
    let mut engine = Vec::new();
    for name in names {
        let verb = Verb::from_query(name).expect("the name is of a verb");
        let is_engine = verb.effect_class() == EffectClass::Engine;
        assert_eq!(is_engine, name.starts_with("engine."), "{name}");
        assert_eq!(is_engine, verb.engine_action().is_some(), "{name}");
        if is_engine {
            engine.push(name);
        }
    }
    let wanted = [
        "engine.compose.remove",
        "engine.container.remove",
        "engine.container.restart",
        "engine.container.reveal",
        "engine.container.start",
        "engine.container.stop",
        "engine.containers.remove",
        "engine.image.remove",
        "engine.networks.remove",
        "engine.removal.cancel",
        "engine.removal.close",
        "engine.volume.size",
        "engine.volumes.remove",
    ];
    assert_eq!(engine, wanted);
}

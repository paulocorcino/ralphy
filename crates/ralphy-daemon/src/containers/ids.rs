//! The shape of the IDs that a page sends, checked before one reaches an engine
//! (ADR-0105 D10). The routes, the verbs and the channel use the same checks.

/// Longer than the ID of any known engine: a Podman one has 71 characters.
const LONGEST_ENGINE_ID: usize = 128;
/// A SHA-256 as text.
const OBJECT_ID: usize = 64;

/// The ID of an engine, as the list of the engines gives it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct EngineKey(String);

impl EngineKey {
    /// `None` for a text that no engine has as its ID.
    pub(crate) fn parse(text: &str) -> Option<Self> {
        let known = |byte: u8| byte.is_ascii_alphanumeric() || matches!(byte, b':' | b'-' | b'_');
        let fits = (1..=LONGEST_ENGINE_ID).contains(&text.len());
        (fits && text.bytes().all(known)).then(|| Self(text.to_owned()))
    }

    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }
}

/// The whole ID of an object of an engine: not a name, and not a short ID, which
/// can become that of another object.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ObjectId(String);

impl ObjectId {
    pub(crate) fn parse(text: &str) -> Option<Self> {
        let known = |byte: u8| matches!(byte, b'0'..=b'9' | b'a'..=b'f');
        let fits = text.len() == OBJECT_ID;
        (fits && text.bytes().all(known)).then(|| Self(text.to_owned()))
    }

    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_id_of_an_engine_or_an_object_has_its_shape() {
        let podman = format!("podman-{}", "0f".repeat(32));
        let old = "7TRN:IPZB:QYBB:VPBQ:UMPP:KARE:6ZNR:XE6T:7EWV:PKF4:ZOJD:TPYS";
        for engine in ["11111111-2222-4333-8444-555555555555", &podman, old] {
            assert!(EngineKey::parse(engine).is_some(), "{engine}");
        }
        for engine in ["", "a/b", "a b", "..", "é", &"a".repeat(129)] {
            assert_eq!(EngineKey::parse(engine), None, "{engine}");
        }
        let id = "0123456789abcdef".repeat(4);
        assert!(ObjectId::parse(&id).is_some());
        let short = id.get(1..).expect("it is ASCII");
        for object in [
            "",
            "shop-db-1",
            short,
            &format!("{id}0"),
            &id.to_uppercase(),
        ] {
            assert_eq!(ObjectId::parse(object), None, "{object}");
        }
    }
}

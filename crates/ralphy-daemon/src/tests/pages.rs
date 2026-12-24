//! The served pages, as `build/ui.rs` wrote them.

// The page tests read the page `build/ui.rs` wrote, not the source file: a
// page put together from parts has only marker lines in its source
// (ADR-0080 D6).
pub(crate) const INDEX_HTML: &str = include_str!(concat!(env!("OUT_DIR"), "/ui/index.html"));
pub(crate) const DETACHED_HTML: &str = include_str!(concat!(env!("OUT_DIR"), "/ui/detached.html"));
pub(crate) const DETACHED_FENCE_HTML: &str =
    include_str!(concat!(env!("OUT_DIR"), "/ui/detached-fence.html"));
pub(crate) const DETACHED_RESOURCES_HTML: &str =
    include_str!(concat!(env!("OUT_DIR"), "/ui/detached-resources.html"));

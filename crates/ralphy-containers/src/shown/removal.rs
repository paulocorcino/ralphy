//! Whether a container is gone once it stops, as one made with `--rm` (ADR-0105 D10).

use bollard::models::ContainerInspectResponse;

use super::wsl_label;
use crate::EngineKind;

/// The bit that `wslc run --rm` writes in the flags of its label (3.0.5, measured). The
/// service of Windows removes that container, and the engine inside says `false`.
const REMOVED_WHEN_IT_STOPS: u64 = 1;

/// `None` when nothing says it.
pub(crate) fn is_removed_when_it_stops(
    kind: EngineKind,
    container: &ContainerInspectResponse,
) -> Option<bool> {
    let host = container.host_config.as_ref();
    let by_engine = host.and_then(|host| host.auto_remove)?;
    if by_engine || kind != EngineKind::WslContainers {
        return Some(by_engine);
    }
    let labels = container.config.as_ref()?.labels.as_ref()?;
    let flags = wsl_label::first_version(labels)?.flags?;
    Some(flags & REMOVED_WHEN_IT_STOPS != 0)
}

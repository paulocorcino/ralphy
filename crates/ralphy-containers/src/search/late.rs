//! The tunnel to WSL containers in a search. The first call of a session that is
//! stopped is longer than the search (3.9 s, measured), so the search answers
//! without it and it goes on to its own limit.

use tokio::task::JoinSet;
use tokio::time::Instant;

use super::{Found, Tried};
use crate::{Limits, Place, Programs, WslContainers};

/// An engine that had not answered when its search ended. It ends when this is
/// dropped.
#[derive(Debug)]
pub struct LateEngine {
    asked: JoinSet<Tried>,
    programs: Programs,
}

impl LateEngine {
    pub(super) fn ask(wsl: &WslContainers, programs: Programs, limits: &Limits) -> Self {
        let place = Place::tunnel(wsl.tunnel());
        let wsl = wsl.clone();
        let until = Instant::now() + limits.tunnel_health;
        let limits = *limits;
        let mut asked = JoinSet::new();
        asked.spawn(async move {
            let reached = place.reach(&limits, until);
            let (mut answer, version) = tokio::join!(reached, wsl.version(limits.socket_health));
            if let Ok(reached) = &mut answer {
                reached.facts.program_version = version;
            }
            (place, answer)
        });
        Self { asked, programs }
    }

    /// The answer when it comes before `until`.
    pub(super) async fn before(&mut self, until: Instant) -> Option<Tried> {
        let answer = tokio::time::timeout_at(until, self.next()).await;
        answer.unwrap_or(None)
    }

    async fn next(&mut self) -> Option<Tried> {
        match self.asked.join_next().await? {
            Ok(tried) => Some(tried),
            Err(stopped) => {
                log::warn!("the search for WSL containers stopped: {stopped}");
                None
            }
        }
    }

    /// `None` when there is nothing more to wait for.
    pub(super) fn still_asked(self) -> Option<Self> {
        (!self.asked.is_empty()).then_some(self)
    }

    /// The engine, or why it cannot be read.
    pub async fn answer(mut self) -> Found {
        // `reach` ends at its own limit.
        let tried = self.next().await.into_iter().collect();
        Found::of(tried, &self.programs)
    }
}

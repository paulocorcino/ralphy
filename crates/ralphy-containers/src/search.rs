//! The search for the engines of this machine (ADR-0105 D5).

use futures_util::future::join_all;
use tokio::time::Instant;

use crate::answer::FoundEngine;
use crate::place::Reached;
use crate::state::Failure;
use crate::{settings, EngineKind, EngineState, Limits, Place};
use crate::{Programs, SweepFailed, TunnelMarker, WslContainers};

mod late;

pub use late::LateEngine;

/// Where to look for engines. Making one reads nothing and calls nothing.
#[derive(Debug, Clone)]
pub struct EngineSearch {
    places: Places,
    wsl: Wsl,
    /// `None` looks for them on the `PATH` in each search.
    programs: Option<Programs>,
    limits: Limits,
}

#[derive(Debug, Clone)]
enum Places {
    /// The usual addresses and those of the operator's settings, read again by
    /// each search.
    OfThisMachine,
    Given(Vec<Place>),
}

/// Where the `wslc` program is.
#[derive(Debug, Clone)]
enum Wsl {
    None,
    /// On the `PATH`, looked for by each search.
    OfThisMachine(TunnelMarker),
    Given(WslContainers),
}

/// What a search found.
#[derive(Debug)]
pub struct Found {
    /// One entry per engine, or per reason there is none.
    pub engines: Vec<FoundEngine>,
    /// Every address, for the log.
    pub tried: Vec<TriedAddress>,
    /// The engine that is still asked, and is in neither list.
    pub late: Option<LateEngine>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TriedAddress {
    /// It holds no user and no password.
    pub address: String,
    pub state: EngineState,
    /// The error code or the exit code of a tunnel that failed.
    pub code: Option<String>,
}

/// The settings that name the engines were not read within the time limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("the container settings of this machine could not be read")]
pub struct SearchFailed;

/// A search with no address, which finds nothing.
impl Default for EngineSearch {
    fn default() -> Self {
        Self::of([], Limits::default())
    }
}

impl EngineSearch {
    /// `marker` is new at each start of the daemon.
    pub fn this_machine(marker: TunnelMarker) -> Self {
        Self {
            places: Places::OfThisMachine,
            wsl: Wsl::OfThisMachine(marker),
            programs: None,
            limits: Limits::default(),
        }
    }

    pub fn of(places: impl IntoIterator<Item = Place>, limits: Limits) -> Self {
        Self {
            places: Places::Given(places.into_iter().collect()),
            wsl: Wsl::None,
            programs: Some(Programs::default()),
            limits,
        }
    }

    #[must_use]
    pub fn with_wsl_containers(mut self, wsl: WslContainers) -> Self {
        self.wsl = Wsl::Given(wsl);
        self
    }

    #[must_use]
    pub fn with_programs(mut self, programs: Programs) -> Self {
        self.programs = Some(programs);
        self
    }

    pub fn limits(&self) -> &Limits {
        &self.limits
    }

    /// Tries every address at the same time, and ends at the search limit.
    pub async fn run(&self) -> Result<Found, SearchFailed> {
        let until = Instant::now() + self.limits.search;
        let wsl = self.wsl_containers(until).await?;
        let programs = self.programs(until).await?;
        let ask = |wsl: WslContainers| LateEngine::ask(&wsl, programs.clone(), &self.limits);
        let mut tunnel = wsl.map(ask);
        let places = without_repeats(self.places(until).await?);
        let answers = places.iter().map(|place| place.reach(&self.limits, until));
        let answers = join_all(answers).await;
        let mut tried: Vec<_> = places.into_iter().zip(answers).collect();
        if let Some(tunnel) = &mut tunnel {
            tried.extend(tunnel.before(until).await);
        }
        Ok(Found {
            late: tunnel.and_then(LateEngine::still_asked),
            ..Found::of(tried, &programs)
        })
    }

    /// Ends the engine tunnels that another life of a daemon left in the session
    /// of WSL containers, and says how many.
    pub async fn end_old_tunnels(&self) -> Result<usize, SweepFailed> {
        let until = Instant::now() + self.limits.search;
        match self.wsl_containers(until).await? {
            Some(wsl) => wsl.end_old_tunnels().await,
            None => Ok(0),
        }
    }

    async fn wsl_containers(&self, until: Instant) -> Result<Option<WslContainers>, SearchFailed> {
        match &self.wsl {
            Wsl::None => Ok(None),
            Wsl::Given(wsl) => Ok(Some(wsl.clone())),
            Wsl::OfThisMachine(marker) => {
                let marker = marker.clone();
                read_until(until, move || settings::wsl_containers(marker)).await
            }
        }
    }

    async fn programs(&self, until: Instant) -> Result<Programs, SearchFailed> {
        match &self.programs {
            Some(programs) => Ok(programs.clone()),
            None => read_until(until, Programs::of_this_machine).await,
        }
    }

    async fn places(&self, until: Instant) -> Result<Vec<Place>, SearchFailed> {
        match &self.places {
            Places::Given(places) => Ok(places.clone()),
            Places::OfThisMachine => read_until(until, settings::places_of_this_machine).await,
        }
    }
}

impl Found {
    fn of(tried: Vec<Tried>, programs: &Programs) -> Self {
        Self {
            tried: tried.iter().map(tried_address).collect(),
            engines: engines(tried, programs),
            late: None,
        }
    }
}

/// What `read` gives, on a thread that may block.
async fn read_until<T: Send + 'static>(
    until: Instant,
    read: impl FnOnce() -> T + Send + 'static,
) -> Result<T, SearchFailed> {
    let read = tokio::time::timeout_at(until, tokio::task::spawn_blocking(read)).await;
    read.map_err(|_elapsed| SearchFailed)?
        .map_err(|_stopped| SearchFailed)
}

/// Each address once. One that the settings name stays named.
fn without_repeats(places: Vec<Place>) -> Vec<Place> {
    let (named, usual): (Vec<_>, Vec<_>) = places.into_iter().partition(Place::is_named);
    let mut kept: Vec<Place> = Vec::new();
    for place in named.into_iter().chain(usual) {
        if !kept.iter().any(|other| other.is_same(&place)) {
            kept.push(place);
        }
    }
    kept
}

type Tried = (Place, Result<Reached, Failure>);

fn tried_address((place, answer): &Tried) -> TriedAddress {
    let failure = answer.as_ref().err();
    let end = failure.and_then(|failure| failure.end.as_ref());
    TriedAddress {
        address: place.address().to_owned(),
        state: failure.map_or(EngineState::Ready, |failure| failure.state),
        code: end.map(ToString::to_string),
    }
}

/// The kind of the engine at a place, when something is there.
fn kind_there((place, answer): &Tried) -> Option<EngineKind> {
    match answer {
        Ok(reached) => Some(reached.facts.kind),
        Err(failure) if failure.state == EngineState::NotInstalled => None,
        Err(_) => Some(place.expected_kind()),
    }
}

fn engines(tried: Vec<Tried>, programs: &Programs) -> Vec<FoundEngine> {
    let known: Vec<EngineKind> = tried.iter().filter_map(kind_there).collect();
    let mut found: Vec<FoundEngine> = Vec::new();
    for (place, answer) in tried {
        let engine = match answer {
            Ok(reached) => Some(FoundEngine::reached(&place, reached, programs)),
            Err(failure) => {
                shown(&place, failure, &known).map(|failure| FoundEngine::failed(&place, failure))
            }
        };
        // Two addresses of one engine are one engine, and so are two that fail
        // in the same way.
        let Some(engine) = engine else { continue };
        match found.iter_mut().find(|old| old.is_same(&engine)) {
            Some(old) => old.absorb(engine),
            None => found.push(engine),
        }
    }
    found
}

/// The failure to show for `place`. An address with nothing there is shown when
/// the settings name it and another one of its kind is known.
fn shown(place: &Place, failure: Failure, known: &[EngineKind]) -> Option<Failure> {
    if failure.state != EngineState::NotInstalled {
        return Some(failure);
    }
    if known.contains(&place.expected_kind()) {
        return place.is_named().then_some(failure);
    }
    place.has_program().then_some(Failure::SOCKET_OFF)
}

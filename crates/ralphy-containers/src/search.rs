//! The search for the engines of this machine (ADR-0105 D5).

use futures_util::future::join_all;
use tokio::time::Instant;

use crate::answer::FoundEngine;
use crate::place::Reached;
use crate::state::Failure;
use crate::{settings, EngineKind, EngineState, Limits, Place};

/// Where to look for engines. Making one reads nothing and calls nothing.
#[derive(Debug, Clone)]
pub struct EngineSearch {
    places: Places,
    limits: Limits,
}

#[derive(Debug, Clone)]
enum Places {
    /// The usual addresses and those of the operator's settings, read again by
    /// each search.
    OfThisMachine,
    Given(Vec<Place>),
}

/// What a search found.
#[derive(Debug, Clone)]
pub struct Found {
    /// One entry per engine, or per reason there is none.
    pub engines: Vec<FoundEngine>,
    /// Every address, for the log.
    pub tried: Vec<TriedAddress>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TriedAddress {
    /// It holds no user and no password.
    pub address: String,
    pub state: EngineState,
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
    pub fn this_machine() -> Self {
        Self {
            places: Places::OfThisMachine,
            limits: Limits::default(),
        }
    }

    pub fn of(places: impl IntoIterator<Item = Place>, limits: Limits) -> Self {
        Self {
            places: Places::Given(places.into_iter().collect()),
            limits,
        }
    }

    pub fn limits(&self) -> &Limits {
        &self.limits
    }

    /// Tries every address at the same time, and ends at the search limit.
    pub async fn run(&self) -> Result<Found, SearchFailed> {
        let until = Instant::now() + self.limits.search;
        let places = without_repeats(self.places(until).await?);
        let answers = places.iter().map(|place| place.reach(self.limits, until));
        let answers = join_all(answers).await;
        let tried: Vec<_> = places.into_iter().zip(answers).collect();
        Ok(Found {
            tried: tried.iter().map(tried_address).collect(),
            engines: engines(tried),
        })
    }

    async fn places(&self, until: Instant) -> Result<Vec<Place>, SearchFailed> {
        match &self.places {
            Places::Given(places) => Ok(places.clone()),
            Places::OfThisMachine => {
                let read = tokio::task::spawn_blocking(settings::places_of_this_machine);
                let read = tokio::time::timeout_at(until, read).await;
                read.map_err(|_elapsed| SearchFailed)?
                    .map_err(|_stopped| SearchFailed)
            }
        }
    }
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
    TriedAddress {
        address: place.address().to_owned(),
        state: answer
            .as_ref()
            .map_or_else(|failure| failure.state, |_| EngineState::Ready),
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

fn engines(tried: Vec<Tried>) -> Vec<FoundEngine> {
    let known: Vec<EngineKind> = tried.iter().filter_map(kind_there).collect();
    let mut found: Vec<FoundEngine> = Vec::new();
    for (place, answer) in tried {
        let engine = match answer {
            Ok(reached) => Some(FoundEngine::reached(reached)),
            Err(failure) => {
                shown(&place, failure, &known).map(|failure| FoundEngine::failed(&place, failure))
            }
        };
        // Two addresses of one engine are one engine, and so are two that fail
        // in the same way.
        if let Some(engine) = engine.filter(|new| !found.iter().any(|old| old.is_same(new))) {
            found.push(engine);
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

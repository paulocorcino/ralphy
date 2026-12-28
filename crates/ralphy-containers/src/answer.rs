//! An engine as the containers view reads it.

use serde::Serialize;

use crate::place::Reached;
use crate::state::Failure;
use crate::{ContainerList, Engine, EngineContainer, EngineFacts, EngineKind, ListCounts};
use crate::{EngineError, EngineReason, EngineState, EngineText, Place, Programs};
use crate::{ObjectKind, Objects, ShellOffer, Transport, TunnelCommand};

/// An engine of this machine, or why there is none at its address.
#[derive(Debug, Clone)]
pub struct FoundEngine {
    standing: Standing,
    /// The addresses that lead here, the one of the client first. An address
    /// that is never called has none.
    ways: Vec<Transport>,
    /// Its command-line program, when this machine has it.
    program: Option<TunnelCommand>,
}

#[derive(Debug, Clone)]
enum Standing {
    Reached(Box<Reached>),
    Failed(Box<EngineAnswer>),
}

/// One engine with its containers, or the reason they cannot be read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EngineAnswer {
    /// `None` for an engine that did not say it.
    pub id: Option<String>,
    pub kind: EngineKind,
    pub state: EngineState,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<EngineReason>,
    /// The error code or the exit code of an engine tunnel that failed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    /// What the engine said about the failure.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub engine_text: Option<EngineText>,
    /// The address that failed, when the operator's settings name it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub endpoint: Option<String>,
    pub version: Option<String>,
    /// The version of `wslc`, for WSL containers.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub program_version: Option<String>,
    pub cpus: Option<u32>,
    /// In bytes.
    pub memory: Option<u64>,
    /// Nobody measured this kind of engine yet.
    pub experimental: bool,
    /// The load that the engine reports does not describe its containers.
    pub limited: bool,
    /// False for an engine of another host that this one only reaches, so the host
    /// it runs on lists it.
    pub runs_here: bool,
    pub containers: Vec<EngineContainer>,
    /// The containers, or the objects, over the limit of one answer.
    pub more: usize,
    /// Only of a read of the counts that the engine answered.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub counts: Option<ListCounts>,
    /// The images, the volumes or the networks, when the read asked for them.
    #[serde(flatten)]
    pub objects: Option<Objects>,
    /// `None` for an engine that did not answer.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shell: Option<ShellOffer>,
}

impl FoundEngine {
    pub(crate) fn reached(place: &Place, reached: Reached, programs: &Programs) -> Self {
        Self {
            program: programs.of(reached.facts.kind).cloned(),
            standing: Standing::Reached(Box::new(reached)),
            ways: place.transport().into_iter().collect(),
        }
    }

    pub(crate) fn failed(place: &Place, failure: Failure) -> Self {
        let endpoint = place.is_named().then(|| place.address().to_owned());
        let answer = EngineAnswer {
            endpoint,
            ..EngineAnswer::without_facts(place.expected_kind(), failure)
        };
        Self {
            standing: Standing::Failed(Box::new(answer)),
            ways: place.transport().into_iter().collect(),
            program: None,
        }
    }

    /// Takes the addresses of `same`, which is this engine or this failure.
    pub(crate) fn absorb(&mut self, same: Self) {
        self.ways.extend(same.ways);
    }

    /// Whether both are one engine, or one failure.
    pub(crate) fn is_same(&self, other: &Self) -> bool {
        match (&self.standing, &other.standing) {
            (Standing::Reached(one), Standing::Reached(two)) => {
                one.facts.id.is_some() && one.facts.id == two.facts.id
            }
            (Standing::Failed(one), Standing::Failed(two)) => one.fails_as(two),
            _ => false,
        }
    }

    /// Whether this is the engine `before`, reached again at the address of its
    /// client.
    pub fn continues(&self, before: &Self) -> bool {
        self.is_at_client_of(before) && self.id() == before.id()
    }

    /// Whether a search that reached this engine makes `before` out of date: its
    /// address now leads here, or this is `before` at another address.
    pub fn replaces(&self, before: &Self) -> bool {
        let moved = self.id().is_some() && self.id() == before.id();
        moved || self.is_at_client_of(before)
    }

    /// Whether this is only the failure of `before`: every address that failed
    /// led to that engine.
    pub fn fails_at(&self, before: &Self) -> bool {
        let failed = matches!(self.standing, Standing::Failed(_));
        failed && !self.ways.is_empty() && self.ways.iter().all(|way| before.ways.contains(way))
    }

    /// Whether this is a failure that can end with no action of a person, as that
    /// of a busy engine.
    pub fn failure_can_pass(&self) -> bool {
        let Standing::Failed(answer) = &self.standing else {
            return false;
        };
        matches!(
            answer.reason,
            Some(EngineReason::TimedOut | EngineReason::Refused | EngineReason::NoConnection)
        )
    }

    /// Whether this is the failure `before` again: the same one, at an address
    /// where that one was.
    pub fn fails_again(&self, before: &Self) -> bool {
        let (Standing::Failed(now), Standing::Failed(then)) = (&self.standing, &before.standing)
        else {
            return false;
        };
        now.fails_as(then) && self.ways.iter().any(|way| before.ways.contains(way))
    }

    fn is_at_client_of(&self, before: &Self) -> bool {
        let client = before.ways.first();
        self.answered().is_some() && client.is_some_and(|way| self.ways.contains(way))
    }

    fn id(&self) -> Option<&str> {
        self.answered()?.1.id.as_deref()
    }

    pub(crate) fn program(&self) -> Option<&TunnelCommand> {
        self.program.as_ref()
    }

    /// The client and the facts of an engine that answered the search.
    pub fn answered(&self) -> Option<(&Engine, &EngineFacts)> {
        match &self.standing {
            Standing::Reached(reached) => Some((&reached.engine, &reached.facts)),
            Standing::Failed(_) => None,
        }
    }

    /// The engine and its containers now.
    pub async fn read(&self) -> EngineAnswer {
        match &self.standing {
            Standing::Failed(answer) => answer.as_ref().clone(),
            Standing::Reached(reached) => match reached.engine.containers(reached.facts.kind).await
            {
                Ok(list) => EngineAnswer {
                    shell: self.shell_offer(),
                    ..EngineAnswer::ready(&reached.facts, list)
                },
                Err(error) => self.unread(error),
            },
        }
    }

    /// The engine and the counts of its images, volumes and networks now.
    pub async fn read_counts(&self) -> EngineAnswer {
        match &self.standing {
            Standing::Failed(answer) => answer.as_ref().clone(),
            Standing::Reached(reached) => EngineAnswer {
                counts: Some(reached.engine.counts().await),
                ..EngineAnswer::unread(&reached.facts, Failure::NONE)
            },
        }
    }

    /// The engine and its objects of the kind `what` now.
    pub async fn read_objects(&self, what: ObjectKind) -> EngineAnswer {
        match &self.standing {
            Standing::Failed(answer) => answer.as_ref().clone(),
            Standing::Reached(reached) => {
                match reached.engine.objects(reached.facts.kind, what).await {
                    Ok((objects, more)) => EngineAnswer {
                        objects: Some(objects),
                        more,
                        ..EngineAnswer::unread(&reached.facts, Failure::NONE)
                    },
                    Err(error) => self.unread(error),
                }
            }
        }
    }

    /// This engine with the reason `error` that it does not answer now.
    pub fn unread(&self, error: EngineError) -> EngineAnswer {
        match &self.standing {
            Standing::Failed(answer) => answer.as_ref().clone(),
            Standing::Reached(reached) => {
                EngineAnswer::unread(&reached.facts, error.after_the_search().into())
            }
        }
    }
}

impl EngineAnswer {
    fn without_facts(kind: EngineKind, failure: Failure) -> Self {
        Self {
            id: None,
            kind,
            state: failure.state,
            reason: failure.reason,
            code: failure.end.map(|end| end.to_string()),
            engine_text: failure.text,
            endpoint: None,
            version: None,
            program_version: None,
            cpus: None,
            memory: None,
            experimental: kind.is_experimental(),
            limited: false,
            runs_here: true,
            containers: Vec::new(),
            more: 0,
            counts: None,
            objects: None,
            shell: None,
        }
    }

    /// Whether both rows would say the same: only an address that is not
    /// supported has nothing else to tell it from another one. The text of the
    /// engine can differ each time.
    pub fn fails_as(&self, other: &Self) -> bool {
        (self.kind, self.state, self.reason) == (other.kind, other.state, other.reason)
            && self.code == other.code
            && (self.state != EngineState::NotSupported || self.endpoint == other.endpoint)
    }

    /// An engine that answered the search and not this read.
    fn unread(facts: &EngineFacts, failure: Failure) -> Self {
        Self {
            id: facts.id.clone(),
            version: facts.version.clone(),
            program_version: facts.program_version.clone(),
            cpus: facts.cpus,
            memory: facts.memory,
            limited: facts.limited,
            runs_here: facts.runs_here,
            ..Self::without_facts(facts.kind, failure)
        }
    }

    fn ready(facts: &EngineFacts, list: ContainerList) -> Self {
        Self {
            containers: list.containers,
            more: list.more,
            ..Self::unread(facts, Failure::NONE)
        }
    }
}

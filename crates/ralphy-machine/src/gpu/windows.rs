//! The GPUs of Windows (ADR-0107 D5): PDH `\GPU Engine(*)\Utilization Percentage`
//! and `\GPU Adapter Memory(*)\Dedicated Usage`, added by their English names, and
//! the name and memory total of each adapter from D3DKMT. The parser of the PDH
//! values is pure and compiled everywhere; only the native read is behind `cfg`.

use std::collections::{BTreeSet, HashMap};
use std::hash::Hash;

use super::{Gpu, Gpus, Sample};
use crate::{Known, Unknown};

#[cfg(windows)]
#[path = "windows_native.rs"]
mod native;
#[cfg(windows)]
pub(super) use native::read_sample;

/// The locally unique id of a graphics adapter: the high part, then the low part.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Luid(pub u64);

impl Luid {
    /// `0x00000000_0x0000D1A5` at the start of `text`, and the text after it.
    fn parse(text: &str) -> Option<(Luid, &str)> {
        let (high, rest) = hex_part(text)?;
        let (low, rest) = hex_part(rest.strip_prefix('_')?)?;
        Some((Luid(u64::from(high) << 32 | u64::from(low)), rest))
    }
}

fn hex_part(text: &str) -> Option<(u32, &str)> {
    let digits = text.strip_prefix("0x")?;
    let end = digits
        .find(|c: char| !c.is_ascii_hexdigit())
        .unwrap_or(digits.len());
    let (hex, rest) = digits.split_at_checked(end)?;
    Some((u32::from_str_radix(hex, 16).ok()?, rest))
}

/// One graphics adapter as D3DKMT gives it.
#[derive(Debug, Clone, PartialEq)]
pub struct Adapter {
    pub luid: Luid,
    pub name: String,
    /// The dedicated video memory, in bytes.
    pub memory_total: Known<u64>,
    /// A renderer in software (Microsoft Basic Render Driver), which Task Manager
    /// does not show either.
    pub software: bool,
}

/// The (instance name, value) pairs of one PDH collection.
#[derive(Debug, Clone, PartialEq)]
pub struct Counters {
    /// `\GPU Engine(*)\Utilization Percentage`, in percent.
    pub engines: Known<Vec<(String, f64)>>,
    /// `\GPU Adapter Memory(*)\Dedicated Usage`, in bytes.
    pub memory: Known<Vec<(String, u64)>>,
}

/// One engine instance: `pid_<pid>_luid_<luid>_phys_<n>_eng_<n>_engtype_<type>`.
struct Engine<'a> {
    pid: u32,
    luid: Luid,
    kind: &'a str,
}

fn engine(instance: &str) -> Option<Engine<'_>> {
    let (pid, rest) = instance.strip_prefix("pid_")?.split_once("_luid_")?;
    let (luid, rest) = Luid::parse(rest)?;
    let (_, kind) = rest.rsplit_once("_engtype_")?;
    Some(Engine {
        pid: pid.parse().ok()?,
        luid,
        kind,
    })
}

/// The adapter of a memory instance: `luid_<luid>_phys_<n>`.
fn memory_adapter(instance: &str) -> Option<Luid> {
    Luid::parse(instance.strip_prefix("luid_")?).map(|(luid, _)| luid)
}

/// The share of each `owner` (an adapter, a process) as Task Manager shows it:
/// each engine type of an adapter summed over its instances, then the busiest
/// type, at most 100. An instance whose name does not parse is skipped.
fn busiest<K>(engines: &[(String, f64)], owner: fn(&Engine<'_>) -> K) -> HashMap<K, f64>
where
    K: Copy + Eq + Hash,
{
    let mut by_type: HashMap<(K, Luid, &str), f64> = HashMap::new();
    for (instance, value) in engines {
        if let Some(engine) = engine(instance) {
            *by_type
                .entry((owner(&engine), engine.luid, engine.kind))
                .or_default() += value;
        }
    }
    let mut busiest: HashMap<K, f64> = HashMap::new();
    for ((key, _, _), sum) in by_type {
        let share = busiest.entry(key).or_default();
        *share = share.max(sum.min(100.0));
    }
    busiest
}

/// The GPU % of each process: its busiest engine type, on any adapter.
pub fn process_gpu(engines: &[(String, f64)]) -> HashMap<u32, f64> {
    busiest(engines, |engine| engine.pid)
}

/// The dedicated memory in use of each adapter, summed over its instances.
fn memory_by_adapter(memory: &[(String, u64)]) -> HashMap<Luid, u64> {
    let mut used: HashMap<Luid, u64> = HashMap::new();
    for (instance, bytes) in memory {
        if let Some(luid) = memory_adapter(instance) {
            let total = used.entry(luid).or_default();
            *total = total.saturating_add(*bytes);
        }
    }
    used
}

/// One GPU per adapter that PDH names, in the order of their ids; the name and
/// memory total come from the D3DKMT adapter of the same id. When PDH gives
/// nothing, each D3DKMT adapter is a GPU with the PDH values unknown. A software
/// adapter is no GPU.
pub fn gpus(counters: &Counters, adapters: &[Adapter]) -> Vec<Gpu> {
    let busy = known(&counters.engines).map(|engines| busiest(engines, |engine| engine.luid));
    let used = known(&counters.memory).map(memory_by_adapter);
    let mut luids: BTreeSet<Luid> = BTreeSet::new();
    luids.extend(busy.iter().flat_map(HashMap::keys));
    luids.extend(used.iter().flat_map(HashMap::keys));
    if busy.is_err() && used.is_err() {
        luids.extend(adapters.iter().map(|adapter| adapter.luid));
    }
    for adapter in adapters.iter().filter(|adapter| adapter.software) {
        luids.remove(&adapter.luid);
    }
    luids
        .into_iter()
        .enumerate()
        .map(|(index, luid)| {
            let adapter = adapters.iter().find(|adapter| adapter.luid == luid);
            Gpu {
                name: adapter
                    .map(|adapter| adapter.name.clone())
                    .filter(|name| !name.is_empty())
                    .unwrap_or_else(|| format!("GPU {index}")),
                busy: value_of(&busy, luid),
                memory_used: value_of(&used, luid),
                memory_total: adapter.map_or(Err(Unknown::Failed), |a| a.memory_total),
            }
        })
        .collect()
}

/// One read of PDH and D3DKMT: the GPUs, and the GPU % of each process from the
/// same engine values.
pub fn sample(counters: &Counters, adapters: &[Adapter]) -> Sample {
    Sample {
        gpus: Gpus {
            gpus: gpus(counters, adapters),
            none_because: None,
        },
        processes: known(&counters.engines).ok().map(process_gpu),
    }
}

fn known<T>(values: &Known<Vec<T>>) -> Known<&[T]> {
    values.as_deref().map_err(|reason| *reason)
}

/// The value of `luid`; an adapter with no value of this kind does not have it.
fn value_of<T: Copy>(values: &Known<HashMap<Luid, T>>, luid: Luid) -> Known<T> {
    let values = values.as_ref().map_err(|reason| *reason)?;
    values.get(&luid).copied().ok_or(Unknown::NotSupported)
}

#[cfg(test)]
#[path = "windows_tests.rs"]
mod tests;

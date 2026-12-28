//! The networks of a container, and the containers it reaches on each of them.

use std::collections::{BTreeSet, HashMap};

use bollard::models::{ContainerInspectResponse, ContainerSummary, EndpointSettings, Network};
use serde::Serialize;

use crate::aliases::{names_of, Aliases};
use crate::shown::own_name;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ContainerNetwork {
    pub name: String,
    /// `None` also when the engine did not say it in time.
    pub driver: Option<String>,
    /// `None` for a container that does not run.
    pub address: Option<String>,
    pub gateway: Option<String>,
    /// The other names of the container on this network.
    pub aliases: Vec<String>,
    pub neighbors: Vec<Neighbor>,
}

/// Another container with an address on the same network.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Neighbor {
    pub id: String,
    pub name: Option<String>,
    pub address: String,
    pub aliases: Vec<String>,
}

/// The networks of a container, by name.
pub(crate) fn own_networks(
    inspected: &ContainerInspectResponse,
) -> HashMap<String, EndpointSettings> {
    let settings = inspected.network_settings.as_ref();
    let networks = settings.and_then(|settings| settings.networks.clone());
    networks.unwrap_or_default()
}

/// The containers of `listed` that the container `id` reaches on its networks `own`.
pub(crate) fn neighbor_ids(
    id: &str,
    own: HashMap<String, EndpointSettings>,
    listed: &[ContainerSummary],
) -> BTreeSet<String> {
    let found = networks(id, own, &[], (listed, &Aliases::new()));
    let neighbors = found.into_iter().flat_map(|network| network.neighbors);
    neighbors.map(|neighbor| neighbor.id).collect()
}

/// The networks `own` of the container `id`, by name. `every` are the networks of the
/// engine, `listed` its containers, and `named` the aliases of those.
pub(super) fn networks(
    id: &str,
    own: HashMap<String, EndpointSettings>,
    every: &[Network],
    (listed, named): (&[ContainerSummary], &Aliases),
) -> Vec<ContainerNetwork> {
    let network = |(name, own): (String, EndpointSettings)| {
        let id_of = own.network_id.as_deref().filter(|id| !id.is_empty());
        let mut same = every.iter().filter(|one| match id_of {
            Some(id) => one.id.as_deref() == Some(id),
            None => one.name.as_deref() == Some(&name),
        });
        ContainerNetwork {
            driver: same.next().and_then(|one| one.driver.clone()),
            address: address(&own),
            gateway: given(own.gateway.as_ref()).or_else(|| given(own.ipv6_gateway.as_ref())),
            aliases: names_of(&own),
            neighbors: neighbors(id, (&name, &own), (listed, named)),
            name,
        }
    };
    let mut networks: Vec<ContainerNetwork> = own.into_iter().map(network).collect();
    networks.sort_by(|a, b| a.name.cmp(&b.name));
    networks
}

fn neighbors(
    id: &str,
    (name, own): (&str, &EndpointSettings),
    (listed, named): (&[ContainerSummary], &Aliases),
) -> Vec<Neighbor> {
    let neighbor = |one: &ContainerSummary| {
        let other = one.id.as_ref().filter(|other| *other != id)?;
        let networks = one.network_settings.as_ref()?.networks.as_ref()?;
        // Two networks of one name are possible, so the ID decides where both have one.
        let there = networks.get(name).filter(|there| {
            let ids = (
                given(there.network_id.as_ref()),
                given(own.network_id.as_ref()),
            );
            !matches!(ids, (Some(theirs), Some(own)) if theirs != own)
        })?;
        Some(Neighbor {
            id: other.clone(),
            name: one.names.as_deref().and_then(own_name),
            address: address(there)?,
            aliases: named
                .get(other)
                .and_then(|networks| networks.get(name))
                .cloned()
                .unwrap_or_else(|| names_of(there)),
        })
    };
    let mut neighbors: Vec<Neighbor> = listed.iter().filter_map(neighbor).collect();
    neighbors.sort_by(|a, b| (&a.name, &a.id).cmp(&(&b.name, &b.id)));
    neighbors
}

fn address(endpoint: &EndpointSettings) -> Option<String> {
    given(endpoint.ip_address.as_ref()).or_else(|| given(endpoint.global_ipv6_address.as_ref()))
}

/// The engine writes an empty text for what is not there.
fn given(text: Option<&String>) -> Option<String> {
    text.filter(|text| !text.is_empty()).cloned()
}

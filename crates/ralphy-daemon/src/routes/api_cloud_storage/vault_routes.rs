//! The routes of `/api/cloud-storage` that read or write a vault or a cloud copy: the restore
//! routes of the page ([`restore`], [`restore_peer`]) and the routes a main daemon calls on this
//! daemon, as its peer ([`main_side`], and the writes of a restore in [`main_restore`]).

use std::sync::Arc;

use axum::extract::{DefaultBodyLimit, Query};
use axum::routing::{get, post};
use axum::{Json, Router};

use super::{main_restore, main_side, restore, restore_peer, CloudShared};
use crate::routes::RouterShared;

/// The restore routes of the page: the copies, the targets, an install, an opened copy, a
/// restored entry and a delete.
pub(super) fn restore_routes(
    s: &RouterShared,
    c: &CloudShared,
    paths: &restore::RestorePaths,
) -> Router {
    let copies = {
        let c = c.clone();
        move |headers| restore::copies_route(c.clone(), headers)
    };
    let install = {
        let (c, paths) = (c.clone(), paths.clone());
        move |headers, Json(body): Json<restore::InstallBody>| {
            restore::install_route(c.clone(), paths.clone(), headers, body)
        }
    };
    let open = {
        let (c, paths) = (c.clone(), paths.clone());
        move |headers, Json(body): Json<restore::OpenBody>| {
            restore::open_route(c.clone(), paths.clone(), headers, body)
        }
    };
    let restore_entry = {
        let (c, paths) = (c.clone(), paths.clone());
        move |headers, Json(body): Json<restore::RestoreEntryBody>| {
            restore::restore_entry_route(c.clone(), paths.clone(), headers, body)
        }
    };
    let delete = {
        let (c, paths) = (c.clone(), paths.clone());
        move |headers, Json(body): Json<restore::DeleteBody>| {
            restore::delete_route(c.clone(), paths.clone(), headers, body)
        }
    };
    let copy_limit = || DefaultBodyLimit::max(restore::COPY_BODY_MAX_BYTES);
    let targets = restore_peer::TargetsAt {
        c: c.clone(),
        registry_path: s.registry_path.clone(),
        identity: s.identity.clone(),
    };
    let targets = move |headers| restore_peer::targets_route(targets.clone(), headers);
    Router::new()
        .route("/api/cloud-storage/targets", get(targets))
        .route("/api/cloud-storage/copies", get(copies))
        .route(
            "/api/cloud-storage/install",
            post(install).layer(DefaultBodyLimit::max(restore::INSTALL_BODY_MAX_BYTES)),
        )
        .route("/api/cloud-storage/open", post(open).layer(copy_limit()))
        .route(
            "/api/cloud-storage/restore-entry",
            post(restore_entry).layer(copy_limit()),
        )
        .route(
            "/api/cloud-storage/delete",
            post(delete).layer(copy_limit()),
        )
}

/// The routes a main daemon calls on this daemon, as its peer.
pub(super) fn main_side_routes(
    s: &RouterShared,
    c: &CloudShared,
    paths: &restore::RestorePaths,
) -> Router {
    let m = main_side::MainSide {
        c: c.clone(),
        registry_path: s.registry_path.clone(),
        auth: Arc::clone(&s.auth),
        identity: s.identity.clone(),
        claim: Arc::clone(&s.cloud_claim),
    };
    let claim = {
        let m = m.clone();
        move |headers, Json(body): Json<main_side::ClaimBody>| {
            main_side::claim_route(m.clone(), headers, body)
        }
    };
    let vaults = {
        let m = m.clone();
        move |headers| main_side::vaults_route(m.clone(), headers)
    };
    let vault = {
        let m = m.clone();
        move |headers, Query(query): Query<main_side::VaultQuery>| {
            main_side::vault_route(m.clone(), headers, query)
        }
    };
    let result = {
        let m = m.clone();
        move |headers, Json(body): Json<main_side::ResultBody>| {
            main_side::result_route(m.clone(), headers, body)
        }
    };
    let install = {
        let (m, paths) = (m.clone(), paths.clone());
        move |headers, Json(body): Json<main_restore::MainInstallBody>| {
            main_restore::install_route(m.clone(), paths.clone(), headers, body)
        }
    };
    let paths = paths.clone();
    let restore_entry = move |headers, Json(body): Json<main_restore::MainEntryBody>| {
        main_restore::restore_entry_route(m.clone(), paths.clone(), headers, body)
    };
    Router::new()
        .route(
            "/api/cloud-storage/main",
            post(claim).layer(DefaultBodyLimit::max(main_side::CLAIM_BODY_MAX_BYTES)),
        )
        .route("/api/cloud-storage/main/vaults", get(vaults))
        .route("/api/cloud-storage/main/vault", get(vault))
        .route(
            "/api/cloud-storage/main/result",
            post(result).layer(DefaultBodyLimit::max(main_side::RESULT_BODY_MAX_BYTES)),
        )
        .route(
            "/api/cloud-storage/main/install",
            post(install).layer(DefaultBodyLimit::max(main_restore::install_body_max_bytes())),
        )
        .route(
            "/api/cloud-storage/main/restore-entry",
            post(restore_entry).layer(DefaultBodyLimit::max(main_restore::entry_body_max_bytes())),
        )
}

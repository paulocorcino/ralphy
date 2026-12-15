//! What a send of a main daemon leaves on its peer when the storage provider fails, and when
//! the send outlasts the claim it started under or loses it to another main daemon.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use ralphy_cloud_storage::{
    CloudStorage, Connection, InMemory, Key, Meta, Object, Space, StorageError,
};

use super::tests::{
    becomes, change_vault, holder, peer_state, send_and_wait, start_main, start_peer,
    stepped_sender, wait_for_claim, PeerSetup, MAIN_A, PEER_ID, REPO,
};
use super::VaultKey;
use crate::main_claim::CLAIM_HOLDS;

const MAIN_B: &str = "01ARZ3NDEKTSV4RRFFQ69G5FAB";

/// What runs before each write of [`BeforeWrite`]; an error fails the write.
type Hook = Box<dyn Fn() -> Result<(), StorageError> + Send + Sync>;

/// A storage provider in memory that runs a hook before each write.
struct BeforeWrite {
    inner: InMemory,
    hook: Hook,
}

impl std::fmt::Debug for BeforeWrite {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BeforeWrite").finish_non_exhaustive()
    }
}

impl BeforeWrite {
    /// A connected provider that runs `hook` before each write.
    fn connected(hook: impl Fn() -> Result<(), StorageError> + Send + Sync + 'static) -> Arc<Self> {
        let storage = Arc::new(Self {
            inner: InMemory::new(),
            hook: Box::new(hook),
        });
        storage.connect().expect("connect");
        storage
    }
}

impl CloudStorage for BeforeWrite {
    fn connect(&self) -> Result<Connection, StorageError> {
        self.inner.connect()
    }
    fn disconnect(&self) -> Result<(), StorageError> {
        self.inner.disconnect()
    }
    fn status(&self) -> Result<Connection, StorageError> {
        self.inner.status()
    }
    fn create(&self, s: &Space, k: &Key, b: &[u8], m: &Meta) -> Result<Object, StorageError> {
        (self.hook)()?;
        self.inner.create(s, k, b, m)
    }
    fn list(&self, space: &Space, prefix: &str) -> Result<Vec<Object>, StorageError> {
        self.inner.list(space, prefix)
    }
    fn get(&self, space: &Space, key: &Key) -> Result<Vec<u8>, StorageError> {
        self.inner.get(space, key)
    }
    fn stat(&self, space: &Space, key: &Key) -> Result<Option<Object>, StorageError> {
        self.inner.stat(space, key)
    }
    fn delete(&self, space: &Space, key: &Key) -> Result<(), StorageError> {
        self.inner.delete(space, key)
    }
}

#[tokio::test]
async fn a_full_quota_is_recorded_on_the_peer_as_a_local_send_records_it() {
    let peer = start_peer(PeerSetup {
        switch_on: true,
        ..PeerSetup::default()
    })
    .await;
    let full = BeforeWrite::connected(|| Err(StorageError::QuotaFull));
    let main = start_main(MAIN_A, &[&peer.descriptor], full);
    wait_for_claim(&peer, MAIN_A).await;
    change_vault(&peer, b"1");
    let failed = || peer_state(&peer)["state"] == "failed";
    assert!(becomes(failed).await, "the send is recorded as failed");
    let words = StorageError::QuotaFull.to_string();
    assert_eq!(
        peer_state(&peer)["error"],
        words.as_str(),
        "{}",
        peer_state(&peer)
    );
    main.stop().await;
}

#[tokio::test]
async fn a_send_that_outlasts_the_claim_is_still_recorded_on_the_peer() {
    let peer = start_peer(PeerSetup {
        switch_on: true,
        ..PeerSetup::default()
    })
    .await;
    let claim = Arc::clone(&peer.claim);
    // Each write ends the claim: the upload took longer than the claim holds.
    let slow = BeforeWrite::connected(move || {
        let then = SystemTime::now() - CLAIM_HOLDS - Duration::from_secs(1);
        let mut claim = claim.lock().expect("the claim lock");
        claim.take(MAIN_A.to_owned(), then);
        Ok(())
    });
    let (main_dir, mut sends, mut inbox) = stepped_sender(&peer, slow);
    sends.claim_round().await;
    let key = VaultKey {
        peer: PEER_ID.to_owned(),
        repo: REPO.to_owned(),
        checkout: None,
    };
    send_and_wait(&mut sends, &mut inbox, key).await;
    let state = peer_state(&peer);
    assert!(
        state["last_version"].is_string(),
        "the peer records the send: {state}"
    );
    sends.stop();
    drop(main_dir);
}

#[tokio::test]
async fn a_send_whose_claim_another_main_took_stamps_no_hash_and_records_nothing() {
    let peer = start_peer(PeerSetup {
        switch_on: true,
        ..PeerSetup::default()
    })
    .await;
    let claim = Arc::clone(&peer.claim);
    // Each write gives the claim to another main daemon, so the renewal is refused.
    let taken = BeforeWrite::connected(move || {
        let mut claim = claim.lock().expect("the claim lock");
        claim.take(MAIN_B.to_owned(), SystemTime::now());
        Ok(())
    });
    let (main_dir, mut sends, mut inbox) = stepped_sender(&peer, taken);
    sends.claim_round().await;
    let key = VaultKey {
        peer: PEER_ID.to_owned(),
        repo: REPO.to_owned(),
        checkout: None,
    };
    let stamps = |sends: &super::Sends| sends.peers[PEER_ID].stamps.get(&key).cloned();
    sends
        .peers
        .get_mut(PEER_ID)
        .expect("the peer")
        .stamps
        .clear();
    send_and_wait(&mut sends, &mut inbox, key.clone()).await;
    assert_eq!(stamps(&sends), None, "the send stamps no hash");
    let state = peer_state(&peer);
    assert!(
        !state["last_version"].is_string(),
        "the peer records no send: {state}"
    );
    sends.stop();
    drop(main_dir);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_long_send_does_not_hold_up_the_claim_rounds() {
    let peer = start_peer(PeerSetup {
        switch_on: true,
        ..PeerSetup::default()
    })
    .await;
    let claim = Arc::clone(&peer.claim);
    let (started, mut upload_started) = tokio::sync::mpsc::unbounded_channel();
    let (release, released) = std::sync::mpsc::channel::<()>();
    let released = Mutex::new(released);
    let first = AtomicBool::new(true);
    // The first upload blocks until the test releases it; the claim it started under ends
    // soon after, so only a claim round that runs meanwhile keeps it.
    let slow = BeforeWrite::connected(move || {
        if first.swap(false, Ordering::SeqCst) {
            let then = SystemTime::now() - CLAIM_HOLDS + Duration::from_millis(300);
            claim
                .lock()
                .expect("the claim lock")
                .take(MAIN_A.to_owned(), then);
            started.send(()).expect("the test waits for the upload");
            let lock = released.lock().expect("the release lock");
            lock.recv_timeout(Duration::from_secs(10))
                .expect("the test releases the upload");
        }
        Ok(())
    });
    let main = start_main(MAIN_A, &[&peer.descriptor], slow);
    wait_for_claim(&peer, MAIN_A).await;
    change_vault(&peer, b"1");
    let blocked = tokio::time::timeout(Duration::from_secs(5), upload_started.recv()).await;
    assert_eq!(blocked, Ok(Some(())), "the upload starts");
    tokio::time::sleep(Duration::from_millis(800)).await;
    let held = holder(&peer);
    release.send(()).expect("the upload waits");
    assert_eq!(
        held.as_deref(),
        Some(MAIN_A),
        "a claim round ran during the upload"
    );
    main.stop().await;
}

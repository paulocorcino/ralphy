//! A login keychain in memory, for the tests of one thread.

use std::cell::{RefCell, RefMut};
use std::collections::BTreeMap;
use std::rc::Rc;

use zeroize::Zeroizing;

use super::{EXISTS_ALREADY, NOT_FOUND};

#[derive(Default)]
pub(super) struct Keychain {
    items: BTreeMap<String, Vec<u8>>,
    /// The status that each call gives in place of its work.
    closed: Option<i32>,
    /// The status that only a read gives.
    unreadable: Option<i32>,
}

type Shared = Rc<RefCell<Keychain>>;

thread_local! {
    static CURRENT: RefCell<Option<Shared>> = const { RefCell::new(None) };
}

/// The fake keychain of this thread, until it is dropped.
pub(in crate::sealed) struct Installed(Shared);

pub(in crate::sealed) fn install() -> Installed {
    let keychain = Shared::default();
    CURRENT.with(|current| current.replace(Some(Rc::clone(&keychain))));
    Installed(keychain)
}

impl Drop for Installed {
    fn drop(&mut self) {
        CURRENT.with(|current| current.replace(None));
    }
}

impl Installed {
    pub(in crate::sealed) fn accounts(&self) -> Vec<String> {
        self.0.borrow().items.keys().cloned().collect()
    }

    /// Makes each call fail with `status`, as a locked keychain does.
    pub(in crate::sealed) fn close(&self, status: Option<i32>) {
        self.0.borrow_mut().closed = status;
    }

    pub(in crate::sealed) fn make_unreadable(&self, status: Option<i32>) {
        self.0.borrow_mut().unreadable = status;
    }
}

pub(super) fn current() -> Option<Shared> {
    CURRENT.with(|current| current.borrow().clone())
}

fn opened(shared: &Shared) -> Result<RefMut<'_, Keychain>, i32> {
    let keychain = shared.borrow_mut();
    match keychain.closed {
        Some(status) => Err(status),
        None => Ok(keychain),
    }
}

pub(super) fn add(shared: &Shared, account: &str, key: &[u8]) -> Result<(), i32> {
    let mut keychain = opened(shared)?;
    if keychain.items.contains_key(account) {
        return Err(EXISTS_ALREADY);
    }
    keychain.items.insert(account.to_owned(), key.to_vec());
    Ok(())
}

pub(super) fn read(shared: &Shared, account: &str) -> Result<Zeroizing<Vec<u8>>, i32> {
    let keychain = opened(shared)?;
    keychain.unreadable.map_or(Ok(()), Err)?;
    let key = keychain.items.get(account).ok_or(NOT_FOUND)?;
    Ok(Zeroizing::new(key.clone()))
}

pub(super) fn delete(shared: &Shared, account: &str) -> Result<(), i32> {
    let mut keychain = opened(shared)?;
    keychain.items.remove(account).map(drop).ok_or(NOT_FOUND)
}

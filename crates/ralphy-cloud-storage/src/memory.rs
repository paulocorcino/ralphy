//! The in-memory adapter: the port's reference behavior, for tests of its callers.

use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use crate::{CloudStorage, Connection, Key, Meta, Object, Space, StorageError};

const ACCOUNT: &str = "memory";

#[derive(Debug, Default)]
struct State {
    connected: bool,
    objects: BTreeMap<(Space, Key), (Object, Vec<u8>)>,
}

/// A storage provider held in a map; it starts disconnected.
#[derive(Debug, Default)]
pub struct InMemory {
    state: Mutex<State>,
}

impl InMemory {
    pub fn new() -> Self {
        Self::default()
    }

    fn connected(&self) -> Result<MutexGuard<'_, State>, StorageError> {
        let state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if state.connected {
            Ok(state)
        } else {
            Err(StorageError::NotConnected)
        }
    }
}

impl State {
    fn insert(&mut self, space: &Space, key: &Key, bytes: &[u8], meta: &Meta) -> Object {
        let object = Object {
            key: key.clone(),
            size: u64::try_from(bytes.len()).unwrap_or(u64::MAX),
            created: jiff::Timestamp::now(),
            meta: meta.clone(),
        };
        let entry = (object.clone(), bytes.to_vec());
        self.objects.insert((space.clone(), key.clone()), entry);
        object
    }
}

impl CloudStorage for InMemory {
    fn connect(&self) -> Result<Connection, StorageError> {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        state.connected = true;
        Ok(Connection::Connected {
            account: ACCOUNT.to_owned(),
        })
    }

    fn disconnect(&self) -> Result<(), StorageError> {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        state.connected = false;
        Ok(())
    }

    fn status(&self) -> Result<Connection, StorageError> {
        Ok(match self.connected() {
            Ok(_) => Connection::Connected {
                account: ACCOUNT.to_owned(),
            },
            Err(_) => Connection::Disconnected,
        })
    }

    fn create(
        &self,
        space: &Space,
        key: &Key,
        bytes: &[u8],
        meta: &Meta,
    ) -> Result<Object, StorageError> {
        let mut state = self.connected()?;
        if state.objects.contains_key(&(space.clone(), key.clone())) {
            return Err(StorageError::Refused(format!("{key} already exists")));
        }
        let layout = (Space::root(), Key::layout());
        if !state.objects.contains_key(&layout) {
            let bytes = serde_json::to_vec(&serde_json::json!({ "layout": 1 }))
                .map_err(|e| StorageError::BadAnswer(e.to_string()))?;
            state.insert(&layout.0, &layout.1, &bytes, &Meta::default());
        }
        Ok(state.insert(space, key, bytes, meta))
    }

    fn list(&self, space: &Space, prefix: &str) -> Result<Vec<Object>, StorageError> {
        let state = self.connected()?;
        Ok(state
            .objects
            .iter()
            .filter(|((s, k), _)| s == space && k.as_str().starts_with(prefix))
            .map(|(_, (object, _))| object.clone())
            .collect())
    }

    fn get(&self, space: &Space, key: &Key) -> Result<Vec<u8>, StorageError> {
        let state = self.connected()?;
        state
            .objects
            .get(&(space.clone(), key.clone()))
            .map(|(_, bytes)| bytes.clone())
            .ok_or(StorageError::NotFound)
    }

    fn stat(&self, space: &Space, key: &Key) -> Result<Option<Object>, StorageError> {
        let state = self.connected()?;
        Ok(state
            .objects
            .get(&(space.clone(), key.clone()))
            .map(|(o, _)| o.clone()))
    }

    fn delete(&self, space: &Space, key: &Key) -> Result<(), StorageError> {
        let mut state = self.connected()?;
        state
            .objects
            .remove(&(space.clone(), key.clone()))
            .map(|_| ())
            .ok_or(StorageError::NotFound)
    }
}

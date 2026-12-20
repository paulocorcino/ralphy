//! The members of each console, as the process registry reads them.

use std::sync::{Arc, PoisonError};

use ralphy_proc_util::container::Totals;

use super::{ManagedSession, SessionManager};
use crate::process_registry::{Activity, Members};

impl SessionManager {
    /// Starts to keep the processes of `managed`, when it has a container.
    pub(super) fn register(&self, managed: &Arc<ManagedSession>) {
        if let Some(containers) = &self.containers {
            let members = Arc::new(ConsoleMembers(Arc::downgrade(managed)));
            self.registry
                .register(managed.info.id, containers.mode(), members);
        }
    }
}

/// The members of one console, read through its session while it lives.
struct ConsoleMembers(std::sync::Weak<ManagedSession>);

impl Members for ConsoleMembers {
    fn members(&self) -> std::io::Result<Vec<u32>> {
        let sess = self
            .0
            .upgrade()
            .ok_or_else(|| std::io::Error::other("the console has ended"))?;
        let members = sess
            .session
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .members();
        members
    }

    fn totals(&self) -> Totals {
        let Some(sess) = self.0.upgrade() else {
            return Totals::default();
        };
        let container = sess
            .session
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .container();
        container.map_or_else(Totals::default, |c| c.totals())
    }

    fn activity(&self) -> Activity {
        self.0.upgrade().map_or_else(Activity::default, |sess| {
            sess.agent_status
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .activity()
        })
    }
}

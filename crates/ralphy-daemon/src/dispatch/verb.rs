//! The verb registry: every verb a browser can name, and its effect class.

mod all;

/// The effect class of a verb (ADR-0036 §2): `Native` runs in-daemon,
/// `Observe`/`Query` read state, `Spawn` launches a detached `ralphy` child,
/// `Mutate` writes daemon-owned state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EffectClass {
    Native,
    Observe,
    Query,
    Spawn,
    Mutate,
    /// A byte-op on the confined workspace (ADR-0036 Write amendment). Runs
    /// in-daemon (`crate::fswrite`), never spawns, and does NOT consult the run lock.
    Write,
}

/// The closed set of remotely-triggerable verbs, in forge-neutral Ralphy words.
/// Anything else, including `kill`/`stop`, is unrepresentable, so no destructive
/// verb can reach a spawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verb {
    /// Start a run, absorbing an overlap into a clean skip (`run --if-idle`).
    Run,
    /// Triage the queue non-interactively (`triage --if-idle --yes`).
    Triage,
    /// Push the queue snapshot (`issues --push`).
    PushQueue,
    /// List one directory level of a repo (Observe: reads state, never spawns).
    TreeList,
    /// Find a repo's entries by name (Observe: walks the tree, never spawns —
    /// ADR-0036 amendment 2026-09-15).
    TreeFind,
    /// Find a repo's text files by content (Observe: reads bytes, never
    /// spawns — ADR-0036 amendment 2026-09-15).
    TreeGrep,
    /// Read a repo file's text (Observe: reads state, never spawns).
    FileRead,
    /// The facts of one path: size, time, type, ignored mark (Observe: reads
    /// state, never spawns — ADR-0036 amendment 2026-10-15).
    FileStat,
    /// The size of one folder, counted by a walk with a budget (Observe: reads
    /// state, never spawns — ADR-0036 amendment 2026-10-15).
    TreeSize,
    /// Read a repo file's bytes as an allowlisted image (Observe: reads state,
    /// never spawns — ADR-0049).
    ImageRead,
    /// List the entries of a zip, tar or tar.gz file (Observe: reads state,
    /// never spawns, never writes an entry — ADR-0091 D7).
    FileEntries,
    /// Read a `.note` file's markdown out of its container (Observe: reads
    /// state, never spawns — ADR-0064 §5).
    NoteRead,
    /// Make, or end, the token of an HTML file whose scripts the operator
    /// allowed (Native: in-daemon, and only on the daemon the browser talks
    /// to, because the route of the token is there — ADR-0089 D3).
    FilePreview,
    /// List the repo's live runs from the snapshot directory (Observe: reads
    /// state, never spawns — ADR-0047 §9).
    RunsList,
    /// Read the repo's resolved config as JSON (Query: `config get --json`).
    ConfigGet,
    /// Read the whole-tracker Kanban board fold (Query: `issues --format json
    /// --board`).
    BoardList,
    /// Read one issue's detail — body, comments, blockers (Query: `issues show
    /// <n> --format json`).
    IssueShow,
    /// Persist a config key (Mutate: `config set`, run-lock-aware).
    ConfigSet,
    /// Clear a config key (Mutate: `config unset`, run-lock-aware).
    ConfigUnset,
    /// Write bytes to a repo file (Write: in-daemon, never spawns).
    FileWrite,
    /// Create a repo file or directory (Write: in-daemon, never spawns).
    FileCreate,
    /// Rename a repo path (Write: in-daemon, never spawns).
    FileRename,
    /// Copy a repo file to a new path (Write: in-daemon, never spawns).
    FileCopy,
    /// Delete a repo path (Write: in-daemon, never spawns).
    FileDelete,
    /// Write a pasted raster image under `.ralphy/clipboard/` with a name the
    /// daemon chooses (Write: in-daemon, never spawns, no client path —
    /// ADR-0055).
    ImageWrite,
    /// Append one part of a file the operator uploads; the last part moves it
    /// to its target (Write: in-daemon, never spawns — ADR-0036 amendment
    /// 2026-10-19).
    FileUpload,
    /// Write a note's markdown into a `.note` container (Write: in-daemon,
    /// never spawns; the target class is the verb's, not the client's —
    /// ADR-0064 §5). The ONE Write verb a `checkout` is honoured on: it
    /// confines against that worktree's own root.
    NoteWrite,
    /// List the repo's local branches (Query: `branch list --format json`).
    BranchList,
    /// Check out a branch (Mutate: `branch switch -- <name>`, run-lock-aware).
    BranchSwitch,
    /// Create a branch from HEAD (Mutate: `branch create -- <name>`, run-lock-aware).
    BranchCreate,
    /// List the workbench worktrees (Query: `worktree list --format json`,
    /// ADR-0063 §2).
    WorktreeList,
    /// Create a workbench worktree (Mutate: `worktree add [--base=<ref>] --
    /// <name>`, run-lock-aware, ADR-0063 §2).
    WorktreeAdd,
    /// Remove a workbench worktree (Mutate: `worktree remove -- <name>`,
    /// run-lock-aware; refused in-daemon while a live session's checkout names
    /// it — ADR-0063 §2).
    WorktreeRemove,
    /// Collect the finished Agent worktrees, or remove the one at `path`
    /// (Spawn: `worktree gc --format json [--path <p> [--discard]]
    /// [--dry-run]`, ADR-0100 D10, D12).
    WorktreeGc,
    /// Add/remove a label on an issue (Mutate: `label set <n> --{op}=<label>`).
    LabelSet,
    /// List the repo's working-tree changes (Query: `changes list --format json`).
    ChangesList,
    /// Read a file's content at a revision (Query: `blob read --revision head
    /// --path <p> --format json`) — the diff tab's original side.
    BlobRead,
    /// Read the branch's upstream state (Query: `sync status --format json`) —
    /// never a network call.
    SyncStatus,
    /// Fetch the branch's remote (Mutate: `sync fetch`, run-lock-aware) — the
    /// operator's own act, never a timer's.
    SyncFetch,
    /// Fast-forward from the upstream (Mutate: `sync pull`, run-lock-aware).
    SyncPull,
    /// Publish the current branch (Mutate: `sync push`, run-lock-aware) — the
    /// OPERATOR's own click, never a run's (ADR-0046 amendment, issue #320).
    SyncPush,
    /// Add paths to the index (Mutate: `changes stage --path=<p>…`,
    /// run-lock-aware).
    ChangesStage,
    /// Remove paths from the index (Mutate: `changes unstage --path=<p>…`,
    /// run-lock-aware).
    ChangesUnstage,
    /// Record the staged index (Mutate: `changes commit --message=<msg>`,
    /// run-lock-aware).
    ChangesCommit,
    /// Discard paths' working-tree changes (Mutate: `changes discard
    /// --path=<p>…`, run-lock-aware).
    ChangesDiscard,
    /// Stop tracking paths: they leave the index and stay on disk (Mutate:
    /// `changes untrack --path=<p>…`, run-lock-aware).
    ChangesUntrack,
    /// Ask a live run to stop (Mutate: `stop --runid=<id>`, docs/adr/0054).
    ///
    /// The ONE Mutate that is NOT run-lock-aware: it acts while a run holds the
    /// lock. It is not a kill: the short-lived `ralphy stop` writes a request the
    /// RUN acts on, so the teardown invariant above holds.
    RunStop,
    /// Throw away the repo's finalized plan (Write: in-daemon, never spawns) —
    /// `.ralphy/plan.md`, and nothing else.
    ///
    /// It takes NO client path: the verb alone fixes the target (ADR-0036 §1), so
    /// the `.ralphy` denylist in [`crate::fswrite`] stays whole. The NEXT run
    /// picks up a finalized plan, so this is the way to change one's mind.
    PlanDiscard,
    /// Drop a project from the daemon's registry (Mutate: `daemon remove <slug>`).
    ///
    /// A Mutate and not a Write: the CLI subcommand is the one owner of the
    /// registry file. It unregisters only; the directory on disk is untouched.
    ProjectRemove,
    /// List the hosts of the SSH config of the computer the daemon runs on
    /// (Query: `host aliases`). The host verbs name no repo and always run
    /// on the daemon the browser is connected to (ADR-0036 amendment
    /// 2026-09-29, ADR-0067).
    HostAliases,
    /// Read the state of a destination's host key (Query: `host key`).
    HostKey,
    /// Add a host key whose fingerprint the operator saw (Mutate: `host trust`).
    HostTrust,
    /// Run the host checks, changing nothing (Spawn: `host check --json`).
    HostCheck,
    /// Make a host a peer (Spawn: `host add --json`).
    HostAdd,
    /// Send this computer's Ralphy to a host (Spawn: `host install --json`).
    HostInstall,
    /// Remove a host (Spawn: `host remove --json`).
    HostRemove,
    /// List one level of folder names on the daemon's disk (Observe, no repo).
    DirList,
    /// Register a folder (Mutate: `daemon add [--init] -- <path>`, no repo).
    ProjectAdd,
    /// Whether a checkout has a vault, and whether it is open (Observe: reads
    /// the vault file and the key store, never spawns — ADR-0092).
    VaultState,
    /// Make the vault of a checkout (Native: in-daemon, never spawns).
    VaultCreate,
    /// Open a vault with its password (Native: in-daemon, never spawns).
    VaultOpen,
    /// Mark the vault file binary in `.gitattributes` (Native: in-daemon).
    VaultAttributes,
    /// Answer the password check of an open vault (Native: in-daemon).
    VaultCheck,
    /// Change the password of an open vault (Native: in-daemon).
    VaultPassword,
    /// The entries of an open vault, with no content (Observe).
    VaultList,
    /// Add a checkout file to the vault (Native).
    VaultAdd,
    /// Take an entry out of the vault; the file stays (Native).
    VaultRemove,
    /// Add a path to the checkout's `.gitignore` (Native).
    VaultIgnore,
    /// The secrets of an open vault, with no hidden value (Observe).
    VaultSecrets,
    /// The value of one field of a secret, for the operator only (Observe).
    VaultReveal,
    /// Make or change a secret and its fields (Native).
    VaultSecretSave,
    /// Take a secret out of the vault (Native).
    VaultSecretRemove,
    /// Take a field out of a secret (Native).
    VaultFieldRemove,
    /// One secret with the values of its text fields only, for the CLI (Observe).
    VaultShow,
    /// The variables of named secrets for `ralphy vault run`; records the use (Native).
    VaultEnv,
    /// Set the value of one field from the CLI; records the use (Native).
    VaultSet,
    /// The versions of a vault entry and the content of one (Observe).
    VaultRead,
    /// Write a version of a vault entry to a checkout file (Native).
    VaultRestore,
    /// The two sides of a merge conflict of the vault file (Observe).
    VaultSides,
    /// Write one side of a merge conflict to the vault file and keep the other (Native).
    VaultPick,
    /// What only the kept other side of a merge conflict holds (Observe).
    VaultOther,
    /// Copy one item of the kept other side into the vault (Native).
    VaultCopy,
    /// Delete the kept other side of a merge conflict (Native).
    VaultDiscard,
    /// Turn the plan quota of this daemon on or off (Native: in-daemon, never spawns).
    QuotaEnable,
}

impl Verb {
    /// Parse a remote verb string. Every string outside the registry — `kill`,
    /// `stop`, `issues`, `""` — yields `None`, so the handler can reject it.
    ///
    /// The bare `stop` and `kill` stay unrepresentable. `run.stop` composes a
    /// fixed `ralphy stop --runid=<id>` argv that writes a request the run acts
    /// on; nothing here can signal a process (docs/adr/0054).
    pub fn from_query(value: &str) -> Option<Verb> {
        match value {
            "run" => Some(Verb::Run),
            "triage" => Some(Verb::Triage),
            "push" => Some(Verb::PushQueue),
            "tree.list" => Some(Verb::TreeList),
            "tree.find" => Some(Verb::TreeFind),
            "tree.grep" => Some(Verb::TreeGrep),
            "file.read" => Some(Verb::FileRead),
            "file.stat" => Some(Verb::FileStat),
            "tree.size" => Some(Verb::TreeSize),
            "file.image" => Some(Verb::ImageRead),
            "file.entries" => Some(Verb::FileEntries),
            "note.read" => Some(Verb::NoteRead),
            "file.preview" => Some(Verb::FilePreview),
            "runs.list" => Some(Verb::RunsList),
            "config.get" => Some(Verb::ConfigGet),
            "board.list" => Some(Verb::BoardList),
            "issue.show" => Some(Verb::IssueShow),
            "config.set" => Some(Verb::ConfigSet),
            "config.unset" => Some(Verb::ConfigUnset),
            "file.write" => Some(Verb::FileWrite),
            "file.create" => Some(Verb::FileCreate),
            "file.rename" => Some(Verb::FileRename),
            "file.copy" => Some(Verb::FileCopy),
            "file.delete" => Some(Verb::FileDelete),
            "image.write" => Some(Verb::ImageWrite),
            "file.upload" => Some(Verb::FileUpload),
            "note.write" => Some(Verb::NoteWrite),
            "branch.list" => Some(Verb::BranchList),
            "branch.switch" => Some(Verb::BranchSwitch),
            "branch.create" => Some(Verb::BranchCreate),
            "worktree.list" => Some(Verb::WorktreeList),
            "worktree.add" => Some(Verb::WorktreeAdd),
            "worktree.remove" => Some(Verb::WorktreeRemove),
            "worktree.gc" => Some(Verb::WorktreeGc),
            "label.set" => Some(Verb::LabelSet),
            "changes.list" => Some(Verb::ChangesList),
            "blob.read" => Some(Verb::BlobRead),
            "sync.status" => Some(Verb::SyncStatus),
            "sync.fetch" => Some(Verb::SyncFetch),
            "sync.pull" => Some(Verb::SyncPull),
            "sync.push" => Some(Verb::SyncPush),
            "changes.stage" => Some(Verb::ChangesStage),
            "changes.unstage" => Some(Verb::ChangesUnstage),
            "changes.commit" => Some(Verb::ChangesCommit),
            "changes.discard" => Some(Verb::ChangesDiscard),
            "changes.untrack" => Some(Verb::ChangesUntrack),
            "run.stop" => Some(Verb::RunStop),
            "plan.discard" => Some(Verb::PlanDiscard),
            "project.remove" => Some(Verb::ProjectRemove),
            "host.aliases" => Some(Verb::HostAliases),
            "host.key" => Some(Verb::HostKey),
            "host.trust" => Some(Verb::HostTrust),
            "host.check" => Some(Verb::HostCheck),
            "host.add" => Some(Verb::HostAdd),
            "host.install" => Some(Verb::HostInstall),
            "host.remove" => Some(Verb::HostRemove),
            "dir.list" => Some(Verb::DirList),
            "project.add" => Some(Verb::ProjectAdd),
            "vault.state" => Some(Verb::VaultState),
            "vault.create" => Some(Verb::VaultCreate),
            "vault.open" => Some(Verb::VaultOpen),
            "vault.attributes" => Some(Verb::VaultAttributes),
            "vault.check" => Some(Verb::VaultCheck),
            "vault.password" => Some(Verb::VaultPassword),
            "vault.list" => Some(Verb::VaultList),
            "vault.add" => Some(Verb::VaultAdd),
            "vault.remove" => Some(Verb::VaultRemove),
            "vault.ignore" => Some(Verb::VaultIgnore),
            "vault.secrets" => Some(Verb::VaultSecrets),
            "vault.reveal" => Some(Verb::VaultReveal),
            "vault.secret.save" => Some(Verb::VaultSecretSave),
            "vault.secret.remove" => Some(Verb::VaultSecretRemove),
            "vault.field.remove" => Some(Verb::VaultFieldRemove),
            "vault.show" => Some(Verb::VaultShow),
            "vault.env" => Some(Verb::VaultEnv),
            "vault.set" => Some(Verb::VaultSet),
            "vault.read" => Some(Verb::VaultRead),
            "vault.restore" => Some(Verb::VaultRestore),
            "vault.sides" => Some(Verb::VaultSides),
            "vault.pick" => Some(Verb::VaultPick),
            "vault.other" => Some(Verb::VaultOther),
            "vault.copy" => Some(Verb::VaultCopy),
            "vault.discard" => Some(Verb::VaultDiscard),
            "quota.enable" => Some(Verb::QuotaEnable),
            _ => None,
        }
    }

    /// The effect class of this verb (ADR-0036 §2). The Spawn verbs reach the
    /// CLI through [`super::spawn_argv`].
    pub fn effect_class(self) -> EffectClass {
        match self {
            Verb::FilePreview
            | Verb::VaultCreate
            | Verb::VaultOpen
            | Verb::VaultAttributes
            | Verb::VaultCheck
            | Verb::VaultPassword
            | Verb::VaultAdd
            | Verb::VaultRemove
            | Verb::VaultIgnore
            | Verb::VaultSecretSave
            | Verb::VaultSecretRemove
            | Verb::VaultFieldRemove
            | Verb::VaultRestore
            | Verb::VaultPick
            | Verb::VaultCopy
            | Verb::VaultDiscard
            | Verb::VaultEnv
            | Verb::VaultSet
            | Verb::QuotaEnable => EffectClass::Native,
            Verb::TreeList
            | Verb::TreeFind
            | Verb::TreeGrep
            | Verb::FileRead
            | Verb::FileStat
            | Verb::TreeSize
            | Verb::ImageRead
            | Verb::FileEntries
            | Verb::NoteRead
            | Verb::RunsList
            | Verb::DirList
            | Verb::VaultState
            | Verb::VaultList
            | Verb::VaultSecrets
            | Verb::VaultReveal
            | Verb::VaultShow
            | Verb::VaultRead
            | Verb::VaultSides
            | Verb::VaultOther => EffectClass::Observe,
            Verb::ConfigGet
            | Verb::BoardList
            | Verb::IssueShow
            | Verb::BranchList
            | Verb::WorktreeList
            | Verb::ChangesList
            | Verb::BlobRead
            | Verb::SyncStatus
            | Verb::HostAliases
            | Verb::HostKey => EffectClass::Query,
            Verb::ConfigSet
            | Verb::ConfigUnset
            | Verb::BranchSwitch
            | Verb::BranchCreate
            | Verb::WorktreeAdd
            | Verb::WorktreeRemove
            | Verb::LabelSet
            | Verb::SyncFetch
            | Verb::SyncPull
            | Verb::SyncPush
            | Verb::ChangesStage
            | Verb::ChangesUnstage
            | Verb::ChangesCommit
            | Verb::ChangesDiscard
            | Verb::ChangesUntrack
            | Verb::RunStop
            | Verb::ProjectRemove
            | Verb::ProjectAdd
            | Verb::HostTrust => EffectClass::Mutate,
            Verb::FileWrite
            | Verb::FileCreate
            | Verb::FileRename
            | Verb::FileCopy
            | Verb::FileDelete
            | Verb::ImageWrite
            | Verb::FileUpload
            | Verb::NoteWrite
            | Verb::PlanDiscard => EffectClass::Write,
            Verb::Run
            | Verb::Triage
            | Verb::PushQueue
            | Verb::WorktreeGc
            | Verb::HostCheck
            | Verb::HostAdd
            | Verb::HostInstall
            | Verb::HostRemove => EffectClass::Spawn,
        }
    }

    /// The git-backed family (ADR-0063 §2, ADR-0036 `checkout`): a selected
    /// `checkout` is the composed command's `current_dir`, so the verb acts on
    /// that worktree's index, working tree and HEAD; the argv is unchanged.
    /// Every other verb ignores the key — `.ralphy/` (config, queue, run lock)
    /// is the primary's and `worktree.*` normalises to the primary itself.
    pub fn takes_checkout_cwd(self) -> bool {
        matches!(
            self,
            Verb::BranchList
                | Verb::BranchSwitch
                | Verb::BranchCreate
                | Verb::ChangesList
                | Verb::ChangesStage
                | Verb::ChangesUnstage
                | Verb::ChangesCommit
                | Verb::ChangesDiscard
                | Verb::ChangesUntrack
                | Verb::BlobRead
                | Verb::SyncStatus
                | Verb::SyncFetch
                | Verb::SyncPull
                | Verb::SyncPush
        )
    }
}

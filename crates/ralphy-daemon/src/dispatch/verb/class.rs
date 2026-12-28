//! The effect class of each verb.

use super::{EffectClass, Verb};

impl Verb {
    /// The effect class of this verb (ADR-0036 §2). The Spawn verbs reach the
    /// CLI through [`crate::dispatch::spawn_argv`].
    pub fn effect_class(self) -> EffectClass {
        match self {
            Verb::FilePreview
            | Verb::VaultCreate
            | Verb::VaultOpen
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
            | Verb::VaultCloudSend
            | Verb::VaultCloudExclude
            | Verb::VaultCloudPick
            | Verb::VaultEnv
            | Verb::VaultSet
            | Verb::QuotaEnable
            | Verb::ContainersEnable
            | Verb::ConsolesSurvey
            | Verb::ConsolesSurveyStatus
            | Verb::ConsolesAutomaticSleep
            | Verb::ConsolesAutomaticSleepStatus => EffectClass::Native,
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
            Verb::EngineContainerStart
            | Verb::EngineContainerStop
            | Verb::EngineContainerRestart
            | Verb::EngineContainerReveal
            | Verb::EngineVolumeSize => EffectClass::Engine,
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

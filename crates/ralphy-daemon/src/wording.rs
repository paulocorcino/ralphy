//! The daemon failures of the wording catalog: `assets/wording/daemon.json`.

use std::sync::OnceLock;

use ralphy_wording::{failure_of, DomainFile, Failure, FailureSet, TextDomain};
use serde_json::{json, Value};

const DAEMON_JSON: &str = include_str!("../../../assets/wording/daemon.json");

/// Why a command the daemon ran failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DaemonFailure {
    /// A `ralphy` command failed with an error that has no failure of its own.
    RalphyFailed,
    /// A bearer caller sent a vault verb that only the ADE may send.
    VaultOperatorOnly,
    /// A vault password came on a request that may have crossed a network in clear text.
    VaultPasswordInClear,
    /// A hidden vault value would travel on a request that may have crossed a network in clear
    /// text.
    VaultSecretInClear,
    /// An older peer refused a vault verb relayed to it.
    VaultOnAPeer,
    /// A relayed vault verb came without a live grant of its checkout.
    VaultPasswordAgain,
    /// A peer is too old to run a relayed vault verb.
    VaultPeerOlder,
    /// A vault verb lacked a text field it needs.
    VaultBadOptions,
    /// The checkout a vault verb named is not known here.
    VaultCheckoutNotFound,
    /// The password and its confirmation differ.
    VaultPasswordsDiffer,
    /// The new password is too short.
    VaultPasswordTooShort,
    /// The checkout already has a vault.
    VaultExists,
    /// The checkout has no vault.
    VaultMissing,
    /// The password does not open the vault.
    VaultWrongPassword,
    /// The vault file could not be read or written as a vault.
    VaultUnreadable,
    /// A step of a vault verb failed on the disk.
    VaultStepFailed,
    /// The vault verb stopped before it answered.
    VaultUnavailable,
    /// The vault of the checkout is not open on this computer.
    VaultClosed,
    /// The path of an entry verb leaves the checkout or names a file the vault cannot keep.
    VaultBadPath,
    /// The path of `vault.add` names no file.
    VaultNotAFile,
    /// The file is larger than one entry may be.
    VaultEntryTooLarge,
    /// The current values of the vault leave no room for the file.
    VaultIsFull,
    /// The vault keeps no entry at the path.
    VaultNoEntry,
    /// A secret or a field has no name, or a control character in its name.
    VaultBadName,
    /// The variable name of a field is not a variable name.
    VaultBadVariable,
    /// Two fields of one secret have the same variable name.
    VaultSameVariable,
    /// The vault has no secret with the name.
    VaultNoSecret,
    /// The secret has no field with the name.
    VaultNoField,
    /// The field is the last one of its secret.
    VaultLastField,
    /// A hidden field was made a text field with no new value.
    VaultKindNeedsValue,
    /// A verb of the CLI came for a vault that is not open on this computer.
    VaultClosedForTheCli,
    /// The folder of a CLI verb is in no project this daemon knows.
    VaultFolderOutsideProjects,
    /// A vault profile name is not a profile name: lowercase letters, digits, `-` and `_`.
    VaultBadProfile,
    /// No secret of the vault is in the profile a command asked for.
    VaultNoProfile,
    /// A CLI verb in an agent worktree named the vault of another folder with `--in`.
    VaultInFromWorktree,
    /// The vault keeps no version of the entry with the hash.
    VaultNoVersion,
    /// The target of a restore is not a file of the checkout.
    VaultBadTarget,
    /// A side of a merge conflict was picked for a vault file that git does not report as unmerged.
    VaultNotInConflict,
    /// A vault file changed or went away outside the daemon, which writes it again only after
    /// the operator picks the file to keep.
    VaultChanged,
    /// A side of a merge conflict was picked while the other side of an earlier conflict is
    /// still kept.
    VaultOtherSideKept,
    /// An item was copied from the other side of a merge conflict, but no other side is kept.
    VaultNoOtherSide,
    /// An item to copy from the other side of a merge conflict is not one only that side holds.
    VaultNotOnOtherSide,
    /// The setup gate refused a request that came without the setup code.
    SetupCodeRequired,
    /// The setup cannot end while the required login has no authenticator.
    SetupNeedsAuthenticator,
    /// The plan quota setting could not be written to `daemon.toml`.
    QuotaSettingNotSaved,
    /// `quota.enable` came with no `enabled` that is true or false.
    QuotaBadOptions,
    /// The containers view setting could not be written to `daemon.toml`.
    ContainersSettingNotSaved,
    /// `containers.enable` came with no `enabled` that is true or false.
    ContainersBadOptions,
    ContainersBadTarget,
    /// An Engine verb came with a bearer: only the ADE may change a container.
    ContainersOperatorOnly,
    /// The containers view of this daemon is off.
    ContainersOff,
    /// A host verb came with a bearer: only the ADE may change a host.
    HostsOperatorOnly,
    /// The key file of a host verb is not a full path on the daemon's computer.
    HostKeyFileNotFullPath,
    /// `host.update` names no host that this computer reaches over SSH.
    HostUpdateBadTarget,
    /// An update job is active, and there is one at a time.
    HostUpdateRuns,
    /// The update job is not the active one, or it asks nothing now.
    HostUpdateNotOpen,
    /// This daemon has no engine with the ID.
    ContainersNoEngine,
    /// The engine has no container with the ID.
    ContainersNoContainer,
    /// Something of the host has a port of the container.
    ContainersPortInUse,
    /// The engine did not answer an operation in time.
    ContainersEngineLate,
    /// An engine gave no answer before a removal sent anything that changes it.
    ContainersNothingSent,
    /// Another removal ran on the engine for the whole time of this one.
    ContainersRemovalRuns,
    /// The engine gave no answer that can be read.
    ContainersEngineNotReachable,
    /// The engine answered an operation with an error status.
    ContainersEngineRefused,
    /// The program of the engine did not start a container.
    ContainersProgramFailed,
    /// A restart would lose the container, because its engine removes it when it stops.
    ContainersRemovedAtStop,
    /// A restart could lose the container, and nothing says whether it would.
    ContainersRemovalUnknown,
    /// The daemon stops, so it begins nothing more in a container.
    ContainersDaemonStops,
    /// A shell was asked for, and this computer has not the program that opens it.
    ContainersNoProgram,
    /// A shell was asked for in a container that has none.
    ContainersNoShell,
    /// A pull was asked for with a text that is no image name.
    ContainersBadImage,
    /// A pull was asked for while the most pulls run.
    ContainersTooManyPulls,
    /// An operation did not reach the peer of the container.
    ContainersNotSent,
    /// The peer got an operation, or may have, and gave no reply.
    ContainersResultUnknown,
    /// `consoles.survey` came with no `on` that is true or false.
    SurveyBadOptions,
    /// The console survey setting could not be written to `daemon.toml`.
    SurveySettingNotSaved,
    /// `consoles.automatic-sleep` came with no `on` that is true or false, or
    /// with minutes out of the limits.
    AutomaticSleepBadOptions,
    /// The automatic sleep setting could not be written to `daemon.toml`.
    AutomaticSleepNotSaved,
    /// `consoles.automatic-start` came with no `on` that is true or false.
    AutomaticStartBadOptions,
    /// The automatic start setting could not be written to `daemon.toml`.
    AutomaticStartNotSaved,
    /// A start that only continues found no conversation that can.
    ConsoleCannotContinue,
    /// The console left the desk while its automatic start waited.
    ConsoleClosed,
}

impl FailureSet for DaemonFailure {
    const DOMAIN: TextDomain = TextDomain::Daemon;

    fn all() -> &'static [Self] {
        &[
            Self::RalphyFailed,
            Self::VaultOperatorOnly,
            Self::VaultPasswordInClear,
            Self::VaultSecretInClear,
            Self::VaultOnAPeer,
            Self::VaultPasswordAgain,
            Self::VaultPeerOlder,
            Self::VaultBadOptions,
            Self::VaultCheckoutNotFound,
            Self::VaultPasswordsDiffer,
            Self::VaultPasswordTooShort,
            Self::VaultExists,
            Self::VaultMissing,
            Self::VaultWrongPassword,
            Self::VaultUnreadable,
            Self::VaultStepFailed,
            Self::VaultUnavailable,
            Self::VaultClosed,
            Self::VaultBadPath,
            Self::VaultNotAFile,
            Self::VaultEntryTooLarge,
            Self::VaultIsFull,
            Self::VaultNoEntry,
            Self::VaultBadName,
            Self::VaultBadVariable,
            Self::VaultSameVariable,
            Self::VaultNoSecret,
            Self::VaultNoField,
            Self::VaultLastField,
            Self::VaultKindNeedsValue,
            Self::VaultClosedForTheCli,
            Self::VaultFolderOutsideProjects,
            Self::VaultBadProfile,
            Self::VaultNoProfile,
            Self::VaultInFromWorktree,
            Self::VaultNoVersion,
            Self::VaultBadTarget,
            Self::VaultNotInConflict,
            Self::VaultChanged,
            Self::VaultOtherSideKept,
            Self::VaultNoOtherSide,
            Self::VaultNotOnOtherSide,
            Self::SetupCodeRequired,
            Self::SetupNeedsAuthenticator,
            Self::QuotaSettingNotSaved,
            Self::QuotaBadOptions,
            Self::ContainersSettingNotSaved,
            Self::ContainersBadOptions,
            Self::ContainersBadTarget,
            Self::ContainersOperatorOnly,
            Self::ContainersOff,
            Self::HostsOperatorOnly,
            Self::HostKeyFileNotFullPath,
            Self::HostUpdateBadTarget,
            Self::HostUpdateRuns,
            Self::HostUpdateNotOpen,
            Self::ContainersNoEngine,
            Self::ContainersNoContainer,
            Self::ContainersPortInUse,
            Self::ContainersEngineLate,
            Self::ContainersNothingSent,
            Self::ContainersRemovalRuns,
            Self::ContainersEngineNotReachable,
            Self::ContainersEngineRefused,
            Self::ContainersProgramFailed,
            Self::ContainersRemovedAtStop,
            Self::ContainersRemovalUnknown,
            Self::ContainersDaemonStops,
            Self::ContainersNoProgram,
            Self::ContainersNoShell,
            Self::ContainersBadImage,
            Self::ContainersTooManyPulls,
            Self::ContainersNotSent,
            Self::ContainersResultUnknown,
            Self::SurveyBadOptions,
            Self::SurveySettingNotSaved,
            Self::AutomaticSleepBadOptions,
            Self::AutomaticSleepNotSaved,
            Self::AutomaticStartBadOptions,
            Self::AutomaticStartNotSaved,
            Self::ConsoleCannotContinue,
            Self::ConsoleClosed,
        ]
    }

    fn code(self) -> &'static str {
        match self {
            Self::RalphyFailed => "ralphy-failed",
            Self::VaultOperatorOnly => "vault-operator-only",
            Self::VaultPasswordInClear => "vault-password-in-clear",
            Self::VaultSecretInClear => "vault-secret-in-clear",
            Self::VaultOnAPeer => "vault-on-a-peer",
            Self::VaultPasswordAgain => "vault-password-again",
            Self::VaultPeerOlder => "vault-peer-older",
            Self::VaultBadOptions => "vault-bad-options",
            Self::VaultCheckoutNotFound => "vault-checkout-not-found",
            Self::VaultPasswordsDiffer => "vault-passwords-differ",
            Self::VaultPasswordTooShort => "vault-password-too-short",
            Self::VaultExists => "vault-exists",
            Self::VaultMissing => "vault-missing",
            Self::VaultWrongPassword => "vault-wrong-password",
            Self::VaultUnreadable => "vault-unreadable",
            Self::VaultStepFailed => "vault-step-failed",
            Self::VaultUnavailable => "vault-unavailable",
            Self::VaultClosed => "vault-closed",
            Self::VaultBadPath => "vault-bad-path",
            Self::VaultNotAFile => "vault-not-a-file",
            Self::VaultEntryTooLarge => "vault-entry-too-large",
            Self::VaultIsFull => "vault-is-full",
            Self::VaultNoEntry => "vault-no-entry",
            Self::VaultBadName => "vault-bad-name",
            Self::VaultBadVariable => "vault-bad-variable",
            Self::VaultSameVariable => "vault-same-variable",
            Self::VaultNoSecret => "vault-no-secret",
            Self::VaultNoField => "vault-no-field",
            Self::VaultLastField => "vault-last-field",
            Self::VaultKindNeedsValue => "vault-kind-needs-value",
            Self::VaultClosedForTheCli => "vault-closed-for-the-cli",
            Self::VaultFolderOutsideProjects => "vault-folder-outside-projects",
            Self::VaultBadProfile => "vault-bad-profile",
            Self::VaultNoProfile => "vault-no-profile",
            Self::VaultInFromWorktree => "vault-in-from-worktree",
            Self::VaultNoVersion => "vault-no-version",
            Self::VaultBadTarget => "vault-bad-target",
            Self::VaultNotInConflict => "vault-not-in-conflict",
            Self::VaultChanged => "vault-changed",
            Self::VaultOtherSideKept => "vault-other-side-kept",
            Self::VaultNoOtherSide => "vault-no-other-side",
            Self::VaultNotOnOtherSide => "vault-not-on-other-side",
            Self::SetupCodeRequired => "setup-code-required",
            Self::SetupNeedsAuthenticator => "setup-needs-authenticator",
            Self::QuotaSettingNotSaved => "quota-setting-not-saved",
            Self::QuotaBadOptions => "quota-bad-options",
            Self::ContainersSettingNotSaved => "containers-setting-not-saved",
            Self::ContainersBadOptions => "containers-bad-options",
            Self::ContainersBadTarget => "containers-bad-target",
            Self::ContainersOperatorOnly => "containers-operator-only",
            Self::ContainersOff => "containers-off",
            Self::HostsOperatorOnly => "hosts-operator-only",
            Self::HostKeyFileNotFullPath => "host-key-file-not-full-path",
            Self::HostUpdateBadTarget => "host-update-bad-target",
            Self::HostUpdateRuns => "host-update-runs",
            Self::HostUpdateNotOpen => "host-update-not-open",
            Self::ContainersNoEngine => "containers-no-engine",
            Self::ContainersNoContainer => "containers-no-container",
            Self::ContainersPortInUse => "containers-port-in-use",
            Self::ContainersEngineLate => "containers-engine-late",
            Self::ContainersNothingSent => "containers-nothing-sent",
            Self::ContainersRemovalRuns => "containers-removal-runs",
            Self::ContainersEngineNotReachable => "containers-engine-not-reachable",
            Self::ContainersEngineRefused => "containers-engine-refused",
            Self::ContainersProgramFailed => "containers-program-failed",
            Self::ContainersRemovedAtStop => "containers-removed-at-stop",
            Self::ContainersRemovalUnknown => "containers-removal-unknown",
            Self::ContainersDaemonStops => "containers-daemon-stops",
            Self::ContainersNoProgram => "containers-no-program",
            Self::ContainersNoShell => "containers-no-shell",
            Self::ContainersBadImage => "containers-bad-image",
            Self::ContainersTooManyPulls => "containers-too-many-pulls",
            Self::ContainersNotSent => "containers-not-sent",
            Self::ContainersResultUnknown => "containers-result-unknown",
            Self::SurveyBadOptions => "survey-bad-options",
            Self::SurveySettingNotSaved => "survey-setting-not-saved",
            Self::AutomaticSleepBadOptions => "automatic-sleep-bad-options",
            Self::AutomaticSleepNotSaved => "automatic-sleep-not-saved",
            Self::AutomaticStartBadOptions => "automatic-start-bad-options",
            Self::AutomaticStartNotSaved => "automatic-start-not-saved",
            Self::ConsoleCannotContinue => "console-cannot-continue",
            Self::ConsoleClosed => "console-closed",
        }
    }

    fn detail_names(self) -> &'static [&'static str] {
        match self {
            Self::RalphyFailed | Self::VaultCheckoutNotFound | Self::VaultUnreadable => &["cause"],
            Self::VaultStepFailed => &["step"],
            Self::ContainersEngineRefused => &["status"],
            Self::ContainersNoProgram => &["program"],
            Self::HostKeyFileNotFullPath => &["example"],
            Self::VaultBadVariable | Self::VaultKindNeedsValue => &["field"],
            Self::VaultSameVariable => &["first", "second"],
            Self::VaultPeerOlder | Self::ContainersResultUnknown => &["env"],
            Self::ContainersNotSent => &["why"],
            Self::VaultBadProfile => &["profile"],
            Self::VaultNoProfile => &["profile", "profiles"],
            Self::VaultOperatorOnly
            | Self::VaultPasswordInClear
            | Self::VaultSecretInClear
            | Self::VaultOnAPeer
            | Self::VaultPasswordAgain
            | Self::VaultBadOptions
            | Self::VaultPasswordsDiffer
            | Self::VaultPasswordTooShort
            | Self::VaultExists
            | Self::VaultMissing
            | Self::VaultWrongPassword
            | Self::VaultUnavailable
            | Self::VaultClosed
            | Self::VaultBadPath
            | Self::VaultNotAFile
            | Self::VaultEntryTooLarge
            | Self::VaultIsFull
            | Self::VaultNoEntry
            | Self::VaultBadName
            | Self::VaultNoSecret
            | Self::VaultNoField
            | Self::VaultLastField
            | Self::VaultClosedForTheCli
            | Self::VaultFolderOutsideProjects
            | Self::VaultInFromWorktree
            | Self::VaultNoVersion
            | Self::VaultBadTarget
            | Self::VaultNotInConflict
            | Self::VaultChanged
            | Self::VaultOtherSideKept
            | Self::VaultNoOtherSide
            | Self::VaultNotOnOtherSide
            | Self::SetupCodeRequired
            | Self::SetupNeedsAuthenticator
            | Self::QuotaSettingNotSaved
            | Self::QuotaBadOptions
            | Self::ContainersSettingNotSaved
            | Self::ContainersBadOptions
            | Self::ContainersBadTarget
            | Self::ContainersOperatorOnly
            | Self::ContainersOff
            | Self::HostsOperatorOnly
            | Self::HostUpdateBadTarget
            | Self::HostUpdateRuns
            | Self::HostUpdateNotOpen
            | Self::ContainersNoEngine
            | Self::ContainersNoContainer
            | Self::ContainersPortInUse
            | Self::ContainersEngineLate
            | Self::ContainersNothingSent
            | Self::ContainersRemovalRuns
            | Self::ContainersEngineNotReachable
            | Self::ContainersProgramFailed
            | Self::ContainersRemovedAtStop
            | Self::ContainersRemovalUnknown
            | Self::ContainersDaemonStops
            | Self::ContainersNoShell
            | Self::ContainersBadImage
            | Self::ContainersTooManyPulls
            | Self::SurveyBadOptions
            | Self::SurveySettingNotSaved
            | Self::AutomaticSleepBadOptions
            | Self::AutomaticSleepNotSaved
            | Self::AutomaticStartBadOptions
            | Self::AutomaticStartNotSaved
            | Self::ConsoleCannotContinue
            | Self::ConsoleClosed => &[],
        }
    }
}

fn daemon_file() -> &'static DomainFile {
    static FILE: OnceLock<DomainFile> = OnceLock::new();
    FILE.get_or_init(|| {
        DomainFile::parse(DAEMON_JSON).expect("daemon.json parses: the wording tests read it")
    })
}

impl DaemonFailure {
    /// The failure with its words from the catalog and `details` as its facts.
    ///
    /// # Panics
    /// Never: `daemon_failures_match_the_catalog` proves every code has an entry
    /// whose placeholders are details of the code.
    pub fn failure(self, details: &[(&str, &str)]) -> Failure {
        failure_of(daemon_file(), self, details)
            .expect("every code has an entry: the wording tests match the set both ways")
    }
}

/// The error reply that carries `failure`, with its words joined into one `message`.
pub(crate) fn failure_reply(failure: &Failure) -> Value {
    let message = failure_message(failure);
    json!({ "status": "error", "message": message, "failure": failure })
}

/// The words of `failure`, joined.
pub(crate) fn failure_message(failure: &Failure) -> String {
    match &failure.text.remedy {
        Some(remedy) => format!("{}. {remedy}", failure.text.cause),
        None => failure.text.cause.clone(),
    }
}

#[cfg(test)]
mod tests {
    use ralphy_wording::check_failures;

    use super::*;

    #[test]
    fn daemon_failures_match_the_catalog() {
        assert_eq!(check_failures::<DaemonFailure>(daemon_file()), Ok(()));
    }

    #[test]
    fn ralphy_failed_reads_its_entry() {
        let failure = DaemonFailure::RalphyFailed.failure(&[("cause", "boom")]);
        assert_eq!(failure.text.cause, "the ralphy command failed");
        assert_eq!(
            failure.text.remedy.as_deref(),
            Some("The daemon log has the reason.")
        );
        assert_eq!(failure.details["cause"], "boom");
    }
}

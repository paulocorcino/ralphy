//! Reading the answer of one peer tree poll: the cycle it makes and the dirs
//! it names.

use super::PollCycle;

/// What one finished poll request told the poller: how the cycle went, and the
/// dirs the peer named.
pub(super) struct PollReply {
    pub(super) cycle: PollCycle,
    pub(super) dirty: Vec<String>,
}

/// The dirs a 200 body names, or `None` when the body is not a poll result.
fn dirty_paths(bytes: &[u8]) -> Option<Vec<String>> {
    let value = serde_json::from_slice::<serde_json::Value>(bytes).ok()?;
    let dirty = value.get("dirty")?.as_array()?;
    Some(
        dirty
            .iter()
            .filter_map(|item| item["path"].as_str().map(str::to_owned))
            .collect(),
    )
}

pub(super) fn read_poll_reply(
    answer: anyhow::Result<(u16, Vec<u8>)>,
    repo_ref: &str,
    failures: u32,
) -> PollReply {
    let empty = |cycle| PollReply {
        cycle,
        dirty: Vec::new(),
    };
    match answer {
        Ok((200, bytes)) => match dirty_paths(&bytes) {
            Some(dirty) if dirty.is_empty() => empty(PollCycle::Quiet),
            Some(dirty) => PollReply {
                cycle: PollCycle::Changed,
                dirty,
            },
            None => {
                // Only the first of a streak is a WARN, as for a transport error
                // below: a peer that refuses one key answers the same body every
                // PEER_POLL_BACKOFF for as long as the tab stays open.
                let body = String::from_utf8_lossy(&bytes)
                    .chars()
                    .take(200)
                    .collect::<String>();
                if failures == 0 {
                    tracing::warn!(
                        repo = %repo_ref,
                        body = %body,
                        "a peer answered a tree poll with something that is not a poll result"
                    );
                } else {
                    tracing::debug!(
                        repo = %repo_ref,
                        failures,
                        body = %body,
                        "a peer answered a tree poll with something that is not a poll \
                        result again"
                    );
                }
                empty(PollCycle::Unreadable)
            }
        },
        Ok((code, _)) => {
            tracing::warn!(repo = %repo_ref, status = code, "a peer refused a tree poll");
            empty(PollCycle::Failed)
        }
        Err(error) => {
            // The first failure of a streak is a WARN because it names the
            // cause — "address already in use" here is the port pool going
            // dry, which is otherwise invisible until the whole panel dies.
            if failures == 0 {
                tracing::warn!(
                    repo = %repo_ref,
                    error = %format!("{error:#}"),
                    "a peer tree poll failed"
                );
            } else {
                tracing::debug!(
                    repo = %repo_ref,
                    failures,
                    error = %format!("{error:#}"),
                    "a peer tree poll failed again"
                );
            }
            empty(PollCycle::Failed)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reply(status: u16, body: &str) -> PollReply {
        read_poll_reply(Ok((status, body.as_bytes().to_vec())), "repo", 0)
    }

    #[test]
    fn a_poll_that_names_dirs_is_changed_and_lists_them() {
        let got = reply(
            200,
            r#"{"dirty":[{"path":"a"},{"nopath":1},{"path":"b/c"}]}"#,
        );
        assert_eq!(got.cycle, PollCycle::Changed);
        assert_eq!(got.dirty, ["a", "b/c"]);
    }

    #[test]
    fn a_poll_with_no_dirs_is_quiet() {
        let got = reply(200, r#"{"dirty":[]}"#);
        assert_eq!(got.cycle, PollCycle::Quiet);
        assert_eq!(got.dirty, Vec::<String>::new());
        assert_eq!(
            reply(200, r#"{"dirty":[{"nopath":1}]}"#).cycle,
            PollCycle::Quiet
        );
    }

    #[test]
    fn a_200_that_is_not_a_poll_result_is_unreadable_never_quiet() {
        assert_eq!(reply(200, r#"{"error":"no"}"#).cycle, PollCycle::Unreadable);
        assert_eq!(reply(200, r#"{"dirty":"x"}"#).cycle, PollCycle::Unreadable);
        assert_eq!(reply(200, "not json").cycle, PollCycle::Unreadable);
    }

    #[test]
    fn a_refusal_or_a_transport_error_is_failed() {
        assert_eq!(
            reply(500, r#"{"dirty":[{"path":"a"}]}"#).cycle,
            PollCycle::Failed
        );
        let error = read_poll_reply(Err(anyhow::anyhow!("refused")), "repo", 3);
        assert_eq!(error.cycle, PollCycle::Failed);
        assert_eq!(error.dirty, Vec::<String>::new());
    }
}

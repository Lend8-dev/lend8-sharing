// SPDX-FileCopyrightText: Copyright Logically Magic Inc. <hello@logicallymagic.com>
// SPDX-FileCopyrightText: Copyright Hamid Jahanzad <Hamid@Jahanzad.com>
// SPDX-FileCopyrightText: Copyright Contributors to the Lend8:Sharing
// SPDX-License-Identifier: Apache-2.0

//! Sentin8:Post notification client - bounded, non-fatal delivery
//! (`DESIGN.md` §5).
//!
//! A notice is posted to Sentin8:Post's `POST /v1/send`. A failed or refused
//! notice never fails a recorded change: the change is already committed and
//! the notice is skipped. The notice names the receiver and plain-words
//! subject and body; nothing here is a second inbox.

use std::time::Duration;

use uuid::Uuid;

/// How long a notice may take before it is left for a later pass.
const NOTICE_BUDGET: Duration = Duration::from_millis(500);

/// Send one notice to Sentin8:Post's `POST /v1/send`.
///
/// Returns whether the notice was accepted. Never fails the caller.
#[allow(clippy::too_many_arguments)]
pub async fn send_notice(
    http: &reqwest::Client,
    post_url: &str,
    env_id: Uuid,
    recipient_user_id: Option<Uuid>,
    recipient_email: Option<&str>,
    subject: &str,
    body: &str,
    message_type: &str,
) -> bool {
    if post_url.trim().is_empty() {
        return false;
    }
    let payload = serde_json::json!({
        "message_type": message_type,
        "category": "marketplace",
        "priority": "normal",
        "recipient_user_id": recipient_user_id,
        "recipient_email": recipient_email,
        "subject": subject,
        "body": body,
        "body_format": "text",
        "env_id": env_id,
        "metadata": { "source": "lend8:sharing", "kind": message_type },
    });
    let request = http
        .post(format!("{}/v1/send", post_url.trim_end_matches('/')))
        .json(&payload);
    match tokio::time::timeout(NOTICE_BUDGET, request.send()).await {
        Ok(Ok(resp)) => resp.status().is_success(),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_notice_budget_is_bounded() {
        assert!(NOTICE_BUDGET <= Duration::from_secs(1));
    }
}

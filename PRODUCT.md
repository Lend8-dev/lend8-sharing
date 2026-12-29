<!--
SPDX-FileCopyrightText: Copyright Logically Magic Inc. <hello@logicallymagic.com>
SPDX-FileCopyrightText: Copyright Hamid Jahanzad <Hamid@Jahanzad.com>
SPDX-FileCopyrightText: Copyright Contributors to the Lend8:Sharing
SPDX-License-Identifier: Apache-2.0
-->

# Lend8:Sharing - one-shot share links and notification requests.

One-shot share links and notification requests.

## Use cases

- A share row is one-shot: created, audited and deleted in the transaction that writes the notification outbox row.
- The receiver email is normalized to lowercase and validated conservatively (one `@`, non-empty local part, domain with a dot).
- The notification outbox row carries the receiver email and the deal reference; the message body is composed by Sentin8:Post.
- No credential or message content is stored on the share row.

## Full documentation

See [README.md](README.md), [DESIGN.md](DESIGN.md) and [BUSINESS.md](BUSINESS.md).

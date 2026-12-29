<!--
SPDX-FileCopyrightText: Copyright Logically Magic Inc. <hello@logicallymagic.com>
SPDX-FileCopyrightText: Copyright Hamid Jahanzad <Hamid@Jahanzad.com>
SPDX-FileCopyrightText: Copyright Contributors to the Lend8:Sharing
SPDX-License-Identifier: Apache-2.0
-->

# Lend8:Sharing - one-shot share links and notification requests.

[![License: Apache 2.0](https://img.shields.io/badge/License-Apache_2.0-blue.svg)](LICENSE)

## 1. Summary

One-shot share links and notification requests. The service owns the `sharing` schema of the `lend8` database, the
`lend8:sharing` service identity, and one PostgreSQL role (`lend8_sharing_service`).

## 2. Motivation

A mortgage marketplace connects a borrower, a broker and a lender who each see
a different slice of the same deal. Keeping this slice behind one schema and
one service means its reads and writes are isolated, its invariants are checked
in one place, and its changes ride the Bus rather than a synchronous call.

## 3. Architecture & High-Level Design

```mermaid
graph TD
    Caller -->|"user token via BFF"| Svc[Lend8:Sharing]
    Svc -->|"FORCE RLS / sharing schema"| PG[(lend8 database)]
    Svc -->|"outbox / POST /v1/produce"| Bus[Sentin8:Bus]
    Svc -->|"POST /v1/audit"| Sys[Sentin8:Sys]
    Svc -->|"verify token"| Auth[Sentin8:Auth]
    Svc -->|"step-5 policy"| Shield[Shield]
```

The service owns no platform infrastructure. Identity, authorization, events,
storage, scheduling and notifications come from the Sentin8 platform services.

## 4. Key Traits and Data Structures

- Tables: `shares`, `share_audit`.
- Every table carries forced row-level security on `env_id`.
- Every range or status rule lives in the handler validation and the schema
  CHECK constraints.

## 5. Internal Implementation & Invariants

- A share row is one-shot: created, audited and deleted in the transaction that writes the notification outbox row.
- The receiver email is normalized to lowercase and validated conservatively (one `@`, non-empty local part, domain with a dot).
- The notification outbox row carries the receiver email and the deal reference; the message body is composed by Sentin8:Post.
- No credential or message content is stored on the share row.

## 6. Operations & Service Contracts

- `GET /v1/health` returns status, service name, version and build hash.
- `catalog.json` at the group root lists the service for the captain catalog.
- `service-registration.json` carries the service identity and telemetry
  property; the binary's `--print-registration` emits scopes, SQL migrations,
  PostgreSQL role, policy set, admin UI and OpenAPI for `sentin8-cli vertical
  init` and `vertical enroll`.

## 7. Development

Build through the group or service Makefile wrappers (`make build`,
`make test`, `make openapi`).

## 8. Unresolved Questions / Future Designs

- The exact provider integration for the related external account stays an
  operator choice resolved by credential reference.

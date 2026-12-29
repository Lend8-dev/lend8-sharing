<!--
SPDX-FileCopyrightText: Copyright Logically Magic Inc. <hello@logicallymagic.com>
SPDX-FileCopyrightText: Copyright Hamid Jahanzad <Hamid@Jahanzad.com>
SPDX-FileCopyrightText: Copyright Contributors to the Lend8:Sharing
SPDX-License-Identifier: Apache-2.0
-->

# Lend8:Sharing - Detailed Design Document

## 1. Scope & Context

The service owns the `sharing` schema of the `lend8` database and the
`lend8:sharing` service identity. It owns no platform infrastructure and no
other service's tables.

```mermaid
graph TD
    Caller -->|"user token via BFF"| Svc[Lend8:Sharing]
    Svc -->|"FORCE RLS / sharing schema"| PG[(lend8 database)]
    Svc -->|"outbox / POST /v1/produce"| Bus[Sentin8:Bus]
    Svc -->|"POST /v1/audit"| Sys[Sentin8:Sys]
    Svc -->|"verify token"| Auth[Sentin8:Auth]
    Svc -->|"step-5 policy"| Shield[Shield]
```

## 2. Runtime Architecture

- Listen port from `LEND8_SHARING_PORT`; DSN from
  `LEND8_SHARING_DATABASE_URL`.
- Boots on the platform `sentin8::shell`.
- Every mutating handler opens a transaction, sets the tenant context, writes
  the domain row, writes the outbox row and writes the audit event, then
  commits.

## 3. Data Model

`sharing.shares` holds the pending one-shot row (deleted on create);
`sharing.share_audit` records every share that was created for the admin table.

Every table enables and forces row-level security on `env_id`; the handler
sets `sentin8_set_tenant_context($1)` on the transaction before the first
query.

## 4. API Surface

| Route | Purpose | Scope |
|---|---|---|
| `POST /v1/shares` | Create a one-shot share link | `lend8:sharing:shares:write` |
| `GET /v1/shares` | List pending share rows | `lend8:sharing:shares:read` |
| `GET /v1/shares/{id}` | Read one share row | `lend8:sharing:shares:read` |

### Operator surface (SDUI)

| Page | Purpose |
|---|---|
| `overview` |
| `shares` |
| `shares/new` |
| `settings` |

Each page is served at `GET /v1/admin/ui/{page}`; its data endpoint is served
at `/v1/admin{endpoint}` and its form submit at `/v1/admin/{resource}`.

### Emitted events

| Event | Fires when |
|---|---|
| `lend8:sharing:share:created` | A share link is created and its notification requested |

## 5. Cross-Cutting Concerns

### Authentication

Every handler verifies the bearer token (or resolves a certificate workload
identity for M2M) then evaluates the Shield policy action for the resource. A
missing scope is `403`; a missing or invalid token is `401`.

### Tenant isolation

Every table enables and forces row-level security on `env_id`; the handler
sets the tenant context and binds `env_id` explicitly in every statement.

### Audit

Every mutating handler writes an audit event in the same transaction. The
shell pushes pending journal rows to `Sentin8:Sys` and retries on failure.

### Health and readiness

`/v1/health` returns status, service name, version and build hash.

## 6. Failure Modes & Recovery

| Situation | Behavior |
|---|---|
| Bus outage | Outbox rows persist and relay retries; no event is lost |
| Sys audit outage | Journal rows persist and the push loop retries |
| Database outage | Handler returns 500; no partial write survives the transaction |

## 7. Concurrency & Performance Model

- Reads are bounded (`LIMIT 200`) and indexed on the entity key.
- Mutating writes lock the target row (`FOR UPDATE`) where a transition is
  checked before it is applied.

## 8. Invariants, Insecure-Defaults Rejected, Unsafe Rationale

- A share row is one-shot: created, audited and deleted in the transaction that writes the notification outbox row.
- The receiver email is normalized to lowercase and validated conservatively (one `@`, non-empty local part, domain with a dot).
- The notification outbox row carries the receiver email and the deal reference; the message body is composed by Sentin8:Post.
- No credential or message content is stored on the share row.

## 9. Testing Strategy

- Unit tests pin the validation and rule set.
- Contract tests pin the SDUI surface and the OpenAPI document.
- The end-to-end suite drives the browser through the BFF proxy only.

## 10. Open Questions

- The provider integration for the related external account stays an operator
  choice resolved by credential reference.

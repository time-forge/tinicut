---
paths:
  - "libs/**"
---

# Shared libs rules (`libs/`)

`kernel`, `ddd`, `db`, `web` are licensed **MIT OR Apache-2.0** so anyone can reuse them, also in closed software.

- **Never depend on `crates/*` or `apps/*`**, and never copy code from them (AGPL) into `libs/`. Code that came from
  `crates/` or `apps/` can move here only if every author of it agrees; ask the user.
- Nothing video-, egui- or TiniCut-specific: no GStreamer, no `Project`, no product names in APIs.
- A lib depends only on other libs and on permissive crates (`deny.toml`).
- Each lib's `Cargo.toml` keeps `license = "MIT OR Apache-2.0"`; the license texts are `libs/LICENSE-MIT` and
  `libs/LICENSE-APACHE`.
- Public API changes break every user of the lib in this repository: run the whole workspace's tests.
- Optional backends are features (`db`: `sqlite`, `postgres`, `testing`); a feature must not be needed to compile the
  default build of another lib.

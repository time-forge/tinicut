---
name: verify-change
description: Checks a TiniCut change before it is reported as done - formats, lints, runs the tests of every crate the change touches (store on Postgres too when the schema or queries change; the screenshot test when the UI changes), then checks the docs. Use before saying a change is finished, fixed or passing.
---

# Verify a change

This skill holds the order of the checks and how to report them. The commands and rules live in the files it names:
read them when you get to that step (a path-scoped rule may not be loaded yet), never from memory.

## 1. Find the parts touched

Run `git status --short` and sort the paths:

| Path | Crates to test | Read |
|---|---|---|
| `libs/**` | the whole workspace (every crate may use a lib) | `.claude/rules/libs.md` |
| `crates/tinicut-model/**` | model, engine, desktop, cli | `.claude/rules/model.md` |
| `crates/tinicut-engine/**` | engine, desktop, cli | `.claude/rules/engine.md` |
| `crates/tinicut-store/**`, `libs/db/**` | store (+ Postgres), desktop | `.claude/rules/database.md` |
| `crates/tinicut-mcp/**` | mcp, desktop | `.claude/rules/mcp.md` |
| `apps/tinicut-desktop/**` | desktop (+ screenshot when the UI changes) | `.claude/rules/desktop-ui.md` |
| `apps/tinicut-cli/**` | cli; render `projects/demo.json` once | `.claude/rules/engine.md` |
| `Cargo.toml`, `Cargo.lock`, `deny.toml` | the whole workspace + `cargo deny check` | `AGENTS.md` "Dependency rules" |
| docs, `.claude/**`, `*.md` only | nothing to run | read the change: links, names and files it mentions exist |

`.claude/rules/testing.md` applies to every part.

## 2. Run the checks

1. `cargo fmt --all --check` and `cargo clippy --workspace --all-targets -- -D warnings` (always, when any `.rs` or
   `Cargo.toml` changed).
2. Tests of each crate touched, once, at the end (`cargo test -p <crate> ...`; while working, run only the test you
   change). `assets/` must exist (`scripts/make-assets.sh`), otherwise the GStreamer tests skip and prove nothing: say
   so in the report.
3. Store on Postgres when the change touches entities, migrations, repositories or queries: `TEST_POSTGRES_URL=...
   cargo test -p db -p tinicut-store` (`AGENTS.md` "Commands"). No Postgres at hand: say it was not run.
4. UI changed: `cargo test -p tinicut-desktop screenshot -- --ignored`, then open the `out/ui-*.png` that show the change
   and look at them.
5. Dependencies changed: `cargo deny check`.
6. Read the totals of every run (passed, failed, ignored, and "skipped: run scripts/make-assets.sh" lines). Every
   failure is reported by name, also when the change did not cause it. Never call a run green from its last lines.

## 3. Conventions and docs

- Read your own diff against `AGENTS.md` and the rules of the parts touched. Run the `convention-reviewer` subagent
  only when the user asks for a review (`CLAUDE.md`).
- Docs the change makes wrong are updated in the same change: `docs/user-guide/` for a user-facing flow,
  `docs/database.md` for the schema, `docs/developer-guide/` and the rule file for a convention, `docs/security.md` for a
  `SEC-xx` item, `docs/roadmap.md` when something planned is done.
- No link from `README.md`, `CONTRIBUTING.md` or `docs/` to an agent file (`AGENTS.md` "Documentation: who reads it").

## 4. Report

Per part: the commands run and their result (totals, or failures by name). Then what was not run and why (for example
"Postgres: not run, no TEST_POSTGRES_URL; no schema change"). The change is done only when every part touched is green;
otherwise say what is red. Never commit (`AGENTS.md` "Git").

@AGENTS.md

## Claude Code

- Topic rules load automatically from `.claude/rules/` when you touch matching files. Keep them in sync with
  `AGENTS.md`; if two instructions conflict, fix the files rather than picking one.
- When a decision in a conversation changes a convention, update `AGENTS.md` or the matching rule file, and
  `docs/developer-guide/` when it states the rule, in the same change; update `docs/roadmap.md` if it contradicts the
  new decision.
- Use the `convention-reviewer` subagent (`.claude/agents/`) to check a change against these conventions **only when
  the user asks for a review** (it costs a fresh context each time); otherwise read your own diff against the rules.
- Project skills in `.claude/skills/`: `verify-change` before reporting a change done. Skills hold steps and their
  order; commands and rules stay in `AGENTS.md` / `.claude/rules/` and skills point to them, never copy them.
- `.claude/settings.json` (committed) denies `git commit`, `push`, `merge`, `tag` and `rebase`, so the "Git" rule of
  `AGENTS.md` is enforced, not only written. It also turns on the `superpowers` plugin
  (`docs/developer-guide/setup.md` "Coding agents").
- GStreamer comes from Homebrew on macOS (`/opt/homebrew`); if a GStreamer test fails with a missing element, check
  `gst-inspect-1.0 <element>` before changing code.

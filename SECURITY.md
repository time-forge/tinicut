# Security policy

TiniCut opens project and media files from anywhere and can let AI agents on your computer read (and later edit) your
project. Security reports get priority over other work. Thank you for reporting problems responsibly.

## Supported versions

TiniCut is before 1.0 and has no packaged releases yet. Security fixes go into `main`.

| Version | Supported |
|---|---|
| `main` | ✅ |
| Anything older | ❌ |

## Reporting a vulnerability

**Do not open a public issue, discussion or pull request for a security problem.**

Report it privately through GitHub: open the repository's **Security** tab and choose **Report a vulnerability**. Only
the maintainers see the report.

Please include:

- the commit, your operating system and GStreamer version;
- the affected part (project files, media handling, the MCP server, the project library, export);
- steps, a project file or a small script to reproduce, and what an attacker gains;
- whether the problem is already known to others or public.

Never include other people's data. Test on your own computer only.

## What happens next

- We acknowledge the report within **7 days**.
- We confirm or reject it, and agree on a severity with you, as soon as we can reproduce it.
- We fix confirmed problems in private, merge the fix, and then publish a GitHub security advisory (with a CVE when it
  applies). We aim to fix within **90 days**; we tell you if it takes longer.
- You are credited in the advisory, unless you prefer not to be.

Please keep the problem private until the advisory is published, or until 90 days have passed, whichever comes first.

## Scope

In scope, for example:

- a project file that makes TiniCut write, delete or send files, run programs, or crash in a way an attacker controls;
- reaching the MCP server without the token, from another computer, or from a web page;
- an agent connected over MCP doing more than the tools allow;
- reading the MCP token or a database password from places other users or programs can see.

Out of scope:

- bugs in GStreamer, its plugins or FFmpeg themselves (report them upstream; tell us if TiniCut should work around
  them);
- attacks that need an administrator account or physical access to an unlocked computer;
- a user opening a project that points to media they would not otherwise open (that is what a project is).

The known open risks and what is done about them are in the [security plan](docs/security.md).

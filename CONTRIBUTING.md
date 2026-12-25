# Contributing to TiniCut

Thank you for helping. TiniCut is early, so bug reports and feedback are as useful as code. Please use English in
issues, pull requests, code and documentation. Everyone who takes part follows the
[code of conduct](CODE_OF_CONDUCT.md); who decides what is in [GOVERNANCE.md](GOVERNANCE.md).

## Security problems

**Do not open a public issue or pull request for a security problem.** Report it privately as described in
[SECURITY.md](SECURITY.md).

## Report a bug or suggest a feature

Open an issue. Search the existing ones first.

For a bug, include:

- the TiniCut commit or version, your operating system and GStreamer version (`gst-inspect-1.0 --version`);
- the steps to reproduce it, what you expected and what happened;
- the error message, and if you can, a small project file and media that show it.

For a feature, describe the problem you want to solve before the solution. The [roadmap](docs/roadmap.md) shows what is
already planned.

## Contribute code

1. **Open an issue first** for a new feature, a change to the project file format or the database, a new dependency,
   or a change to existing behaviour, so we can agree on the approach. Small fixes and documentation can go straight to
   a pull request.
2. Fork the repository and create a branch from `main`.
3. Set up your machine: [developer guide, Setup](docs/developer-guide/setup.md).
4. Make the change, with tests.
5. Run the checks below.
6. Open a pull request against `main`. Say what changes and why, link the issue, and add a screenshot or a short
   recording for UI changes.

A maintainer reviews every pull request. CI runs on every pull request (format, lint, tests, license and advisory
check, secret scan).

## Requirements for a change

- **One topic per pull request**, with as little impact on existing code as possible.
- **Tests first.** A bug fix or a new behaviour comes with an automated test that fails without the change. Not needed
  for documentation, configuration or purely visual changes.
- **Architecture and conventions.** Keep to the [architecture](docs/developer-guide/architecture.md) (dependencies
  point inward, the model stays pure, only the engine uses GStreamer) and the
  [conventions](docs/developer-guide/conventions.md).
- **Security.** Read [Secure coding](docs/developer-guide/secure-coding.md) before writing code that takes a value from
  outside (project files, agent requests, paths). Never log or commit secrets.
- **Database changes** work on both SQLite and PostgreSQL and update [database.md](docs/database.md).
- **Project file format.** Older project files must still open: new fields have defaults.
- **Documentation.** Update the [user guide](docs/user-guide/README.md) when something changes for users.
- **Dependencies** have a license `cargo deny check` accepts; add them to the root `Cargo.toml`.
- **Commit messages** are short and start with a type: `feat:`, `fix:`, `docs:`, `refactor:`, `test:`, `chore:`.
- **Sign off your commits** (`git commit -s`): it certifies the [Developer Certificate of Origin](https://developercertificate.org),
  that you wrote the change or have the right to submit it under the project's license.

You may use AI tools. You are responsible for what you submit: understand it, and test it yourself.

## Checks

```bash
./scripts/make-assets.sh                                  # once, for the GStreamer tests
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo deny check                                          # when dependencies change
```

Database changes also run on PostgreSQL and UI changes run the screenshot test: see
[Testing](docs/developer-guide/testing.md).

## License

TiniCut is licensed in two parts ([LICENSE](LICENSE)): `libs/` under MIT OR Apache-2.0, everything else under
AGPL-3.0-or-later. Unless you state otherwise, a contribution you submit is licensed under the same terms as the part
of the repository it changes.

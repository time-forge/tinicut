# Governance

How decisions are made in TiniCut, who makes them, and what each role is responsible for.

## Model

TiniCut has a single maintainer today, who owns the repository and decides. Contributions are welcome from anyone
(see [CONTRIBUTING.md](CONTRIBUTING.md)); the project moves to a group of maintainers as people join who keep
contributing.

## Roles

| Role | Who | Responsibilities |
|---|---|---|
| **Maintainer** | The repository owner | Sets the direction ([roadmap](docs/roadmap.md)); reviews and merges pull requests; makes releases; handles security reports ([SECURITY.md](SECURITY.md)) and conduct reports ([CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md)); keeps the documentation current; manages repository settings and access |
| **Contributor** | Anyone who opens an issue or a pull request | Follows [CONTRIBUTING.md](CONTRIBUTING.md) and the code of conduct; tests their change; answers review comments |
| **Security reporter** | Anyone who reports a vulnerability privately | Follows [SECURITY.md](SECURITY.md) and keeps the problem private until it is fixed |

## How decisions are made

- **Day-to-day changes** (bug fixes, documentation, small features) are decided in the pull request: the maintainer
  reviews and merges, or explains what is missing.
- **Larger changes** (a new feature, a change to the project file format or the database, a new dependency, a change
  to existing behaviour, a new convention) start with an issue, so the approach is agreed before the code. Decisions
  that set a convention are written down in the [developer guide](docs/developer-guide/README.md); plans in the
  [roadmap](docs/roadmap.md).
- **Security decisions** are recorded in the [security plan](docs/security.md), one item per risk, with its status and
  reason.
- The maintainer has the final word while there is one maintainer. Disagreements are discussed in the open, on the
  issue or pull request, with reasons.

## Licensing of contributions

TiniCut is licensed in two parts ([LICENSE](LICENSE)): `libs/` under MIT OR Apache-2.0, everything else under
AGPL-3.0-or-later. Contributions come in under the same license as the part they change, with a Developer Certificate
of Origin sign-off. Contributors keep their copyright.

Open item: if the project ever offers a build under other terms (for example a paid edition), contributions to the AGPL
part would need a contributor license agreement first. No such agreement exists today, and none will apply
retroactively without each contributor's consent.

## Becoming a maintainer

A contributor who has made several good contributions over some months, reviews other people's work and follows the
project's conventions may be invited by the maintainers to become one. A new maintainer gets write access and must
have two-factor authentication on their GitHub account. A maintainer who steps down, or who is inactive for a year,
loses write access; they can be invited again.

## Continuity

All project assets are on GitHub (code, issues, CI). No build step depends on a person's machine or a private secret.
Anyone can fork the project under its license and continue it. While there is a single maintainer, the project stops
taking changes if that person can no longer work on it; giving a second trusted person owner access is an open item.

## Changing this document

Changes to this document go through a pull request like any other change.

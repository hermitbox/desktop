# Hermitbox Desktop

The guide for anyone changing this repository, agent or human.

Hermitbox Desktop: the app that installs and runs hermitbox on your own machine (Linux first, then macOS and Windows), shows the sandboxes running there and on your linked machines, and connects your AI agents to them. It is not for: the daemon, the control service, the CLI or the SDKs (hermitbox/hermitbox), or the marketing site (hermitbox/site).

## Rules

- **hermitbox's own rules apply here too.** Read [hermitbox/hermitbox's AGENTS.md](https://github.com/hermitbox/hermitbox/blob/main/AGENTS.md):
  how hermitbox decides, values from elsewhere, structure, commits, no accidental mentions and the
  code review rules hold in this repository as written there.
- **Only the public API.** This repository reaches hermitbox through its public API, its published
  SDK and its CLI, at pinned versions. It never copies or links hermitbox's code. A feature that
  needs something the API lacks goes to hermitbox/hermitbox first.
- **The design system is used as it is.** Its tokens, fonts, components and art are vendored
  unchanged with their digests pinned, never edited here.
- **Decisions** go in `docs/decisions.md`, one line each: the choice and why. Every third-party
  project used is listed there with its version and licence before it is used.
- **Licence:** AGPL-3.0-only ([LICENSE.md](LICENSE.md)).

## Commits and pull requests

Signed, as their author, with no attribution lines. A subject and a pull request's title say the
change in 50 characters or fewer, with no closing period (`scripts/check-subject.sh`). Never `@`
before a name in a commit message or a pull request (`scripts/check-mentions.sh`). Main takes
squash merges of pull requests only.

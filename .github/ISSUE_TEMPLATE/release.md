---
name: Release
about: Plan a crates.io release of the five library crates (maintainers)
title: "Release: <version> — <main changes>"
labels: "release"
assignees: ""
---

Tracking issue for the next crates.io release. This issue is the plan; nothing is
changed or published until the owner approves it. See `docs/RELEASING.md`.

- **Baseline:** latest completed release tag (`just release-baseline`) and its release link.
- **Candidate:** `main` at `<commit>`. If anything else merges before publishing,
  re-run the review and update this issue.
- **xgpui:** version required, and the xgpui release this follows (link its notes).

## Local validation

Host, date and result of `just pre-pr` on the candidate. A failure blocks the release.

## Decision needed

Version questions the policy can't settle (for example a breaking change that
could be a minor), with options and a recommendation. Delete if none.

## Version

| Crate | Published | Next | Kind | Why |
| --- | --- | --- | --- | --- |
| `xgpui-luma` |  |  |  |  |
| `xgpui-luma-color` |  |  |  |  |
| `xgpui-luma-look-radix` |  |  |  |  |
| `xgpui-luma-look-shadcn` |  |  |  |  |
| `xgpui-luma-plot` |  |  |  |  |

### Dependency pins to raise

Internal and xgpui requirements that must change, and why.

## Changes since the baseline

Merged PRs grouped by crate. Separate source changes from README, manifest and
test-only changes.

## Release notes (draft)

Highlights, migration notes for each breaking change, and public API changes with
links to their approvals.

## Checklist

Work under `issue-<N>/epic` with one PR per concern (see `AGENTS.md`).

- [ ] Local validation recorded
- [ ] Owner decisions answered
- [ ] Release PR into the epic: version, pins, README and site install snippets, `Cargo.lock`
- [ ] Docs PR into the epic: `pages/` for the new versions (not deployed yet)
- [ ] Epic merged into `main` by the owner; Compile Check green
- [ ] `plan` and `dry-run` reviewed
- [ ] Tag `release-YYYY-MM-DD-COMMIT` pushed and draft release created
- [ ] `publish` run succeeded; verification table on the release and release published
- [ ] Fresh crates.io consumer built
- [ ] Documentation site deployed and checked live
- [ ] Lessons learned written; durable ones added to `docs/RELEASING.md`

## Lessons learned

Filled in after the release: what worked, what caused friction, suggested changes.

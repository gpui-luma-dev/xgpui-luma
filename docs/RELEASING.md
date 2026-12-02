# Releasing XGPUI-Luma

This guide covers publishing the five library crates to crates.io and deploying
the documentation site. It is adapted from the xgpui repository's
[RELEASING.md](https://github.com/gpui-luma-dev/xgpui/blob/main/docs/RELEASING.md);
Luma is simpler (one shared version, no per-crate version table), so several of
xgpui's steps collapse.

> **Status: draft.** Written from the workflow and tooling. Items marked *Open*
> need an owner decision before this is the authoritative guide.

| Step | Who | Result |
| --- | --- | --- |
| 1. Release issue | agent | Candidate review, versions, draft notes and checklist; no repository changes |
| 2. Decisions | owner | Open questions answered on the issue |
| 3. Release PRs | agent, owner merges | Version bump, pins, docs and notes merged to `main` via the epic |
| 4. Plan and dry-run | owner dispatches, agent reviews | `plan` and `dry-run` results reviewed |
| 5. Tag and draft record | agent | Release tag on the merged commit and a draft GitHub release |
| 6. Publish | owner dispatches, agent verifies | Crates uploaded and verified; verification table added and the release published |
| 7. Verify | agent | Fresh consumer builds against crates.io |
| 8. Deploy the docs | owner dispatches, agent verifies | Documentation site deployed and checked live |

**Who runs the workflows.** For the first few releases the owner dispatches
every GitHub Actions workflow by hand (steps 4, 6 and 8), as was done for
xgpui. The agent prepares the exact command and inputs, waits for the run,
reads the result and records it on the issue, but does not dispatch. Once the
process has proven itself, the owner can hand dispatch to the agent by
updating this section. (For 1.1.0 the agent dispatched each run, but only
when the owner told it to for that specific run.)

Before starting or advancing a release, verify that every repository involved
(including `../xgpui`) has no uncommitted or untracked changes. Keep trial edits
out of other repositories.

## What is published

Five crates share one workspace version (`[workspace.package].version`):

`xgpui-luma`, `xgpui-luma-color`, `xgpui-luma-look-radix`,
`xgpui-luma-look-shadcn`, `xgpui-luma-plot`.

The apps, `xgpui-lab`, `luma-docs-embed` and `luma-release` are not published.
The `.lss` style language ships inside `xgpui-luma` as `xgpui_luma::style::lss`. Luma and xgpui have separate version
numbers. Luma's releases generally follow an xgpui release.

## Versioning policy

Luma follows semver on its public API.

- **Patch:** compatible fixes and documentation.
- **Minor:** new capabilities that keep supported APIs.
- **Major:** deliberate breaking changes to supported public APIs. This includes
  raising the minimum `xgpui` major, because Luma re-exports and exchanges xgpui
  types.
- The libraries accept compatible xgpui releases (for example `6.0.0` admits
  `6.x`). Raise the minimum only when Luma needs a newer xgpui API or fix.
  `Cargo.lock` pins what CI and local builds validate.

*Open:* the xgpui guide asks for a written rationale per crate. Luma bumps all
five together; state here if that should change.

## 1. Release issue — agent

Start a release only when the owner says the project structure is settled. A
refactor or reorganization that turns up while preparing a release is its own
issue and PR, merged to `main` first; it never becomes a decision inside the
release issue, and the release is restarted from the new `main`. (The first
attempt for 1.1.0, #499, was closed for this reason: a crate-layout decision
was buried in the issue, and the release restarted on a new issue, #506.)

When the owner asks for a release, open an issue from the **Release** template
(`.github/ISSUE_TEMPLATE/release.md`) titled
`Release: <version> — <main changes>`. Change nothing in the repository in this
step. The issue is the plan the owner reviews; it follows the branch pattern in
`AGENTS.md`, so its work lives on `issue-<N>/epic`.

Fill in the template. The baseline is the latest completed release tag (`just release-baseline`; see
[Release records](#release-records)). The candidate
is current `main`, recorded by commit. Re-run the review if anything merges before
the tag. For the candidate:

- CI is green, including the **Compile Check** workflow (macOS, Windows x64 and
  arm64, Linux; `-D warnings`).
- Run the local equivalent of CI: `just pre-pr`. It runs formatting, script
  tests, workspace Clippy, the library and doc tests, workflow, pages and Wasm
  checks, and `git diff --check`.
- If an xgpui release is the reason for this one, read its release notes and
  confirm Luma compiles against it (`cargo check --workspace --all-targets
  --all-features`). Include migration notes for any breaking change.
- Review every merged PR since the baseline and group
  the changes by crate. Include the example apps' user-visible work (for
  example XGPUI Lab) in the notes even though they are not published.
- Draft the full release notes in the issue, since they become the body of the
  draft GitHub release. Write each migration row from a verified replacement;
  don't leave placeholder rows such as "see #NNN", which would be published.

## 2. Decisions — owner

Answer the issue's open decisions. The agent records each answer in the issue.

Ask the owner only what the policy can't settle, normally the version number.
Public API changes were approved in their own PRs and are linked from the
issue, not approved again here, and the agent does not run a separate
approval round. A release is not a questionnaire.

## 3. Release PRs — agent, owner merges

Follow `AGENTS.md`: create `issue-<N>/epic` from `origin/main`, branch each
concern as `issue-<N>/<short-task-slug>` and target the epic. Usually this is one
release PR plus a docs PR (`pages/` for the new versions; merged, not deployed).
Run focused checks on each PR; the full cross-platform CI runs on the PR from the
epic into `main`. The release PR contains:

- the new workspace version and every internal requirement
  (`xgpui-luma = { version = ... }` and the other four) in the root `Cargo.toml`;
- the xgpui requirements, if they changed;
- install snippets in the crate READMEs and `pages/index.html` (versions,
  framework versions and the "Updating to" section);
- `Cargo.lock`.

Check `git grep` for the previous version number to catch stale snippets. The
owner merges the epic into `main`; the agent does not.

## 4. Plan and dry-run — owner dispatches, agent reviews

Both modes upload nothing and can run from any branch. In GitHub Actions run
**Release Library Crates to crates.io** with `mode`:

- **plan:** inspects the candidate archives and registry versions. Each crate
  reports `publish-needed`, `already-published` or `version-conflict`.
- **dry-run:** also performs registry-backed package and build verification.
  Dependents of unpublished crates are verified during publishing.

`dry-run` already performs everything `plan` does, so a separate `plan`
dispatch adds nothing: use one `dry-run` (or the local plan) as the check, then
`publish`. For a first release of a crate set, expect `dry-run` to verify only
the root crate (`xgpui-luma`) and report `blocked-unpublished-dependencies` for
the other four; that is normal, because they are verified while publishing.
These jobs run on macOS, where queue waits of 10 to 25 minutes occurred.

Locally: `just publish-crates --mode plan` or `just preflight-release`
(a dry-run). Changed packaged contents under an existing version fail the plan:
bump the version instead.

## 5. Tag and draft record — agent

On the merged `main` commit, **before any upload**:

- Create the remote tag `release-YYYY-MM-DD-COMMIT`: the commit's UTC date and
  its first 12 hex characters. Verify that it resolves to the full commit SHA.
  Each distinct commit gets its own tag; a retry of the same release reuses it.
- Create a **draft** GitHub release on that tag with the issue's title, the
  reviewed notes and the old → new version table. Keep a copy of the title and
  body.
- Add the tag and the draft's link to the issue.

```sh
git tag release-YYYY-MM-DD-COMMIT FULL_COMMIT_SHA
git push origin release-YYYY-MM-DD-COMMIT
gh release create release-YYYY-MM-DD-COMMIT --draft --verify-tag \
  --title "TITLE" --notes-file NOTES.md
```

## 6. Publish — owner dispatches, agent verifies

Publication runs only from `main` and requires the `CARGO_REGISTRY_TOKEN`
Actions secret. Before dispatching, confirm the repository can use it: an
organization secret must list this repository under its repository access, and
`gh api repos/<owner>/<repo>/actions/organization-secrets` must show it. If it
does not, the run fails at the publish step with "Publication requires
CARGO_REGISTRY_TOKEN" after every earlier check has passed (this happened on
the second 1.1.0 attempt). Dispatch **Release Library Crates to crates.io** with
`mode: publish`, the exact `tag`, and `confirmation` set to
`publish FULL_COMMIT_SHA` (the full SHA verified in step 5).

```sh
gh workflow run release.yml --ref main -f mode=publish \
  -f tag=release-YYYY-MM-DD-COMMIT -f "confirmation=publish FULL_COMMIT_SHA"
```

Before anything uploads, the workflow checks that the tag is well formed, that
its suffix and the confirmation match the commit, that the commit is in `main`'s
history, and that the draft release exists. It then checks out the tagged commit,
tests and lints the release tool, runs Clippy and the tests for the five crates,
publishes missing versions in dependency order and verifies each upload's registry
contents. Last, it:

1. builds `xgpui-luma-<tag>.tar.gz`, its SHA-256 and a `manifest.json`;
2. attaches them to the draft, appends the verification table to the reviewed
   notes (see [Release records](#release-records)) and publishes the draft. A
   pre-release version (containing `-`) is marked as a pre-release.

The workflow never creates or moves a tag. Per-crate reports, logs and prepared
archives are uploaded as the `release-diagnostics-<run>-<attempt>` artifact.

**On failure:** keep the tag and draft. A run whose job is "not acquired by
Runner" (macOS capacity) fails with no steps and uploads nothing; rerun the
same dispatch. Rerun the same tag where it's safe;
versions already published with identical contents are skipped. Never change an
uploaded version's contents or move its tag. A source fix needs a repair PR, a
new commit, a new tag and a new draft. Mark the old draft **superseded** and keep
its tag.

## 7. Verify — agent

- Read the diagnostics artifact. Every crate must be `published-verified` or
  `already-published`, and the source SHA must match the tag.
- Build a fresh consumer outside the checkout using only the exact versions from
  crates.io, with no path patches. The `cargo add` lines in the release notes are
  the template. State the host and what it did not cover. Append the result to
  the GitHub release.
  For 1.1.0 the consumer was the documentation site's own sample: the
  `Cargo.toml · crates.io` and `src/main.rs` blocks in `pages/index.html`,
  copied into a new crate outside the repository and built with `cargo build`.
  That also checks the site's install snippet. Launching the app is a GUI
  launch and needs the owner's approval.
- Recheck that the tag still resolves to the published commit.

## 8. Deploy the docs — owner dispatches, agent verifies

Dispatch **Check and deploy documentation site** (`docs.yml`) from `main`. It
runs the browser-runtime Clippy and packaging tests, checks the documentation
JavaScript and images, builds the Wasm runtime and deploys. Prefer running it
after the crates are on crates.io, because the site's install instructions name
the new versions. After deployment confirm the live site shows the new
versions (the install snippet and the "Updating to" heading on `index.html`),
that `examples/pkg/manifest.json` and the Wasm bundle it names are served, and
that at least one embedded example (for example
`examples/embed.html?id=button-basic`) renders without console errors.

The deployed site lives in `pages/`; `docs/` holds internal Markdown and is
never uploaded.

After deployment, write the issue's **Lessons learned**, move anything durable
into this guide, tick the checklist and close the issue.

Documentation-only changes need no crate release: merge to `main` and dispatch
the same workflow. A docs-only deployment is not a new release baseline.

## Release records

The GitHub release is the durable record, and the baseline for the next release is
read from past releases. Keep the human notes and the old → new table, and the
workflow appends a separate three-column table with every crate and its actual
result:

```markdown
| Crate | Version | Result |
| --- | --- | --- |
| `xgpui-luma` | VERSION | published-verified |
| `xgpui-luma-color` | VERSION | already-published |
```

A release is **completed** when it is published, its tag matches
`release-YYYY-MM-DD-COMMIT`, all five crates are listed, and each result is
`published-verified` or `already-published`. Mark abandoned partial releases
**incomplete** or **superseded**, keeping their tags; they are never a baseline.
Releases from before this process (`v1.0.x`) have no table, so the first
baseline is chosen by hand.

Find the baseline with:

```sh
just release-baseline
```

## Tools

| Tool | Purpose |
| --- | --- |
| `tools/release` (`luma-release`) | Plans, dry-runs and publishes the five crates; reports per crate |
| `just publish-crates [--mode plan\|dry-run\|publish]` | Runs it locally; publish needs the token and a clean tree |
| `just preflight-release` | Dry-run |
| `just preflight-pages` | Builds and verifies the Pages artifact locally; never deploys |
| `just release-baseline` | Latest completed `release-YYYY-MM-DD-COMMIT` release (read-only, needs `gh`) |
| `scripts/release_record.py` | Renders the verification table and finds the baseline |
| `scripts/test_release_workflow.py` | Tests for the release workflow's finish step |

## Known gaps

- There is no `release-check` equivalent: version, pin and README-snippet drift
  are checked by hand (step 3).
- Publishing is one workflow job; xgpui runs separate preflight, packaging and
  publish stages that each require the previous stage's report.
- Nothing automates the fresh-consumer check. Step 7 describes the by-hand
  version used for 1.1.0.
- Nothing checks that `CARGO_REGISTRY_TOKEN` is available to the repository
  before a publish dispatch (step 6).

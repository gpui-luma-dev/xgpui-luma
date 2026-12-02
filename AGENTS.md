# xgpui-luma repository instructions

## Scope

This guide applies to repository work. If `AGENTS.local.md` exists in this
checkout, read it before deciding how to handle branches, issues, pull requests,
pushes, merges, or UI app launches. Keep that file excluded from Git.

Read the relevant repository instructions and source modules, including Rust
implementations, before making changes. Keep responses concise and prefer
short bullets. The root `README.md` is independently maintained. Obtain
explicit user approval before editing it.

## Repository map

| Path | Start here for |
| --- | --- |
| `crates/sdk/` | Shared controls, layouts, interaction, and theme contracts. |
| `crates/look-shadcn/` and `crates/look-radix/` | Look-specific implementations of the SDK contracts. |
| `crates/luma-color/`, `crates/plot/`, and `crates/l10n/` | Color, plotting, and localization. |
| `crates/sdk/src/style/lss/` | The `.lss` style language (`xgpui_luma::style::lss`), part of the SDK crate. |
| `apps/` | Luma Studio, Radix Studio, Plot Viz, XGPUI Lab, and shell examples. |
| `pages/` and `apps/docs-embed/` | GitHub Pages documentation site and embedded examples. |
| `docs/` | Internal Markdown notes, performance records and the release guide (`RELEASING.md`). Not deployed. |
| `justfile`, `tools/release/`, and `.github/workflows/` | Development recipes, release tooling, and CI. Check the relevant workflow for targets, features, and display requirements. |

## Showcasing new UI features

Integrate each new user-visible feature into the relevant Luma studio, demo,
or lab under `apps/`. Prefer an existing view or add a named view when the
feature needs its own entry. Make it easy to find and try when the app opens.

Build interactive controls with SDK controls and theme factories such as
`ShadcnLook`, `*Builder`, and `.spawn(cx)`. Avoid recreating buttons,
checkboxes, inputs, or other interactive chrome with styled `div` elements.

Obtain explicit user approval before launching any GUI, including demos,
startup checks, smoke tests, and probes that open a window. Approval to
implement, build, or test covers headless work. After launch approval, open
the affected view and exercise the feature.

## Validation matrix

Run commands from the repository root. Use `just` to list available recipes.
On Windows, the recipes require Git for Windows Bash on PATH. While launch
approval is pending, continue with headless checks.

| Change | Validation |
| --- | --- |
| Rust logic | Run `cargo fmt --all`, Clippy, and focused tests for the affected packages and features when possible. `just sdk-clippy` and `just sdk-test` cover the SDK suites. |
| XGPUI Lab | Run `just lab-test` and `just lab-clippy`. Use `just lab-build` to build without launching. |
| Windowing, input, or rendering | Add a headless regression check where possible. For behavior that requires a live window, run the applicable probe on a supported platform after launch approval. |
| Documentation site or embedded examples | Use `just pages-check` for the site and `just wasm-check` for the embedded examples. |

For a reproducible bug, add or extend a regression check that fails before the
fix. Use a unit test when it can exercise the failure. Report what ran, which
platforms CI covered, and what remains unverified. Rely on CI for Windows and
Linux branch validation and leave manual maintainer testing on those platforms
until changes reach `main`. Agents can reproduce issues on an available
machine. Do not ask the maintainer to test a branch or suggest remote-run scripts.

## Rust and public API review

Follow existing error-handling conventions. Introduce panics in library code
only where existing conventions allow them. Use explicit types where they
improve readability. Keep public API changes minimal and documented.

For each public SDK API change, explain its purpose, source and serialization
compatibility where applicable, migration requirements, and whether it belongs
in a look or another crate. Present the concrete changes for user review after
implementation and verification and before finalizing or releasing the API.

## Branches and pull requests

- Check local and remote issue branches before creating another. Obtain
  explicit user permission before keeping more than one issue branch open.
- For an assigned issue, use `issue-<ISSUE_ID>/epic`. If the remote epic is
  missing, create it from `origin/main` and push it. Branch subtasks from the
  epic as `issue-<ISSUE_ID>/<short-task-slug>` and target the epic in each PR.
- Create linked worktrees beside the repository, for example
  `../xgpui-luma-issue-154`. Never place one under `/private`, including
  `/private/tmp`.
- Keep diffs small. You may create, push, and update PRs targeting the epic
  without further approval. Never commit directly to `main` or `develop`.
  Obtain explicit approval before merging a PR into `main` or closing a PR.

## Cleanup and handoff

- After a task PR merges, verify its branch was merged, remove its clean
  worktree, and delete the branch locally and remotely.
- Keep the epic until it merges into `main`, then apply the same cleanup.
  Obtain explicit approval before deleting unmerged work or a dirty worktree.
- State the current checkout's branch and explain any branches or worktrees
  left behind.

## Releases

Before starting or advancing a release, verify that every repository involved
has no uncommitted or untracked changes. Keep trial edits out of other
repositories, including xgpui.

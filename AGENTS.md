# xgpui-luma repository instructions

## Scope

This guide applies to repository work. If `AGENTS.local.md` exists in this
checkout, read it for the maintainer's personal preferences (for example,
whether to use worktrees). It supplements this guide and stays excluded from
Git. Branch, pull request, merge, and cleanup rules are in this file.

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

Obtain explicit user approval before launching any GUI, including demos,
startup checks, smoke tests, and probes that open a window. Approval to
implement, build, or test covers headless work. After launch approval, open
the affected view and exercise the feature.

## App-local controls

Keep app-specific controls in `apps/<app>/`. When several pages need the
same control, share one implementation within the app.
Move a control into the SDK and look crates only when the task calls for a
shared SDK component.

Follow the SDK's design and construction patterns. Compose existing SDK
controls using the app's look, builders, and `.spawn(cx)`. Use theme tokens
for styling and `div` for layout and decoration. Avoid recreating buttons,
checkboxes, inputs, or other interactive controls with styled `div` elements
and custom click handlers. Preserve SDK keyboard, focus, and accessibility
behavior.

For example, the XGPUI Lab player in `apps/xgpui-lab/src/lab_controls/`
shares the toolbar, focus handling, and overlay fades. Each page supplies
its own animation commands and timing.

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

## Rust workflow

- During iterative edits and refactoring, run only
  `cargo check --tests --message-format=short`. Do not run `cargo build` or a
  bare `cargo test` across the whole workspace in intermediate steps; the test
  suite is large and full builds stall iteration.
- Run targeted tests for the module or binary you touched:
  `cargo test --lib <module> -- --nocapture` or `cargo test --test <file>`.
  Skip doctests unless public doc comments changed.
- Keep refactors tightly scoped. Do not rewrite unrelated modules or extract
  unrequested traits. Do not add `.clone()`, `Arc`/`Rc`, `Box::leak`, `'static`
  bounds, or `unsafe` only to silence the borrow checker without explaining why
  ownership cannot be restructured.
- Before reporting a multi-file refactor complete, run
  `cargo clippy --workspace --all-targets -- -D warnings` (or `-p <crate>`) and
  `cargo fmt --all -- --check`.
- When changing behavior, update or consolidate existing tests rather than
  duplicating them. Prefer table-driven assertions in one `#[test]` for several
  input/output cases of the same function.

## Starting a new issue

- Before switching branches or editing, check the worktree, current branch,
  upstream tracking, and remotes. Verify that `origin` points to the intended
  GitHub repository before fetching it. Verify the intended base before
  creating an issue branch.
- Check local and remote issue branches before creating another. Obtain
  explicit user permission before keeping more than one issue branch open.
- Check whether the current branch was left over from a previous PR. Preserve
  any existing changes. If the checkout contains unrelated work, say so and ask
  before moving it. Starting an issue does not authorize cleanup.

The epic and bug-fix rules below apply unless the user explicitly invokes
Quick fix. Git approval applies to both workflows.

## Branches and pull requests (epic branch pattern)

- For an assigned issue (`<ISSUE_ID>`), isolate all related work under
  `issue-<ISSUE_ID>/epic`. If `origin/issue-<ISSUE_ID>/epic` is missing, create
  it from `origin/main` and push it.
- Branch subtasks from the epic as `issue-<ISSUE_ID>/<short-task-slug>`. Always
  set the PR base to the epic. Never target `main` directly unless the user
  explicitly says so for that change.
- Keep diffs small. The PR approval rule below applies even when the base
  branch is the epic.
- Worktrees, when the user asks for one, go beside the repository (for example
  `../xgpui-luma-issue-154`), never under `/private`, including `/private/tmp`.

## Quick fix

- When the user explicitly asks for a Quick fix, create a GitHub issue for it,
  branch from current `origin/main` as `issue-<ISSUE_ID>/<short-task-slug>`, and
  complete the work there. Skip the epic branch. Run the applicable checks
  and present the changes for review. Only with explicit user approval for
  this fix's PR, push the branch and open a PR targeting `main` that links
  the issue.
- After opening the PR, wait for the required CI checks on the latest commit
  and report the result.
  If another commit is pushed, wait for its checks before reporting the PR
  ready. Report any required checks that remain failing or blocked.
  Documentation-only changes skip Compile Check by design.

## Bug fixes

- A bug found while testing work in progress belongs to that work. Fix it on a
  branch off that work's epic (`issue-<ISSUE_ID>/<fix-slug>`). If the user
  approves a PR, target the epic. Describe the bug in the approved PR or the
  original issue. Do not open a new issue for it.
- Name a standalone fix branch `fix/<short-slug>`. Ask the user which branch it
  targets. Target `main` only when the user says so.

## Git approval

- **Obtain explicit user approval for each PR before creating or reopening
  it.** This applies to drafts, epic branches, bug fixes, and Quick fixes.
  Approval for one PR never carries over to a different task or follow-up.
- Requests to implement, test, commit, push, or do a Quick fix do not
  authorize a PR. Without explicit PR approval, show the changed files and
  verification results, then stop for review. If the user asks to review
  first, wait for their approval after that review.
- Do not merge pull requests, close pull requests, or push directly to `main`
  without the user's explicit approval. Never commit directly to `develop`.
- Requests to publish, deploy, release, or finish work do not by themselves
  authorize merging a pull request or pushing directly to `main`. Ask for
  approval of the specific action first.

## Cleanup and handoff

- After a task PR merges, verify its branch was merged, then delete it locally
  and remotely (and remove its worktree if one exists).
- Keep the epic until it merges into `main`, then apply the same cleanup. Obtain
  explicit approval before deleting unmerged work or a dirty worktree.
- State the current checkout's branch and explain any branches or worktrees
  left behind.

## Releases

Before starting or advancing a release, verify that every repository involved
has no uncommitted or untracked changes. Keep trial edits out of other
repositories, including xgpui.

# Contributing to TinyWorld

## Before you start

Open an issue before proposing a feature, adding a dependency, changing CI, packaging or releases, or moving code
between Rust crates. Describe the problem and the outcome you want. For small fixes, documentation or tests, you
can open a pull request directly.

Read our [code of conduct](CODE_OF_CONDUCT.md). Report security issues privately using the
[security policy](SECURITY.md).

## Development setup

Follow the [development guide](DEVELOPMENT.md) for Windows prerequisites and development commands.
Run JavaScript checks from the repository root.

## Branches and commits

Start from the latest `main`. Use a `feat/`, `fix/`, `refactor/`, `docs/`, `chore/` or `ci/` branch.
Never commit directly to `main`. To update your branch, rebase onto or merge all of `origin/main`.
Avoid cherry-picking individual commits from it.

Write commit subjects and PR titles in English using Conventional Commits. A squash merge uses the PR title
as the commit subject on `main`. Describe the outcome for users, for example
`feat(fishing): add a lantern pond for night fishing`. In the commit body, explain the behavior, defaults and reason.

Choose a scope when appropriate from `overlay`, `sim`, `backend`, `settings`, `chat`, `notes`, `importer`,
`sprites`, `fishing`, `music`, `website`, `ci`, `docs` and `deps`.

## What to include

- For a bug fix, add a regression test that fails before the fix whenever practical.
- For UI, sprites and pixel art, include before and after images at 1:1 scale. Use GIFs to show motion.
  Follow the [sprite guide](docs/sprites.md). Do not use AI to draw or edit pet frames.
- Explain in a `// SAFETY:` comment why each Rust `unsafe` block is sound. Clippy refuses a block without one.
- Update both `vi.json` and `en.json` for user-facing text.
- For Windows behavior, record the tested Windows build, monitor count and display scaling.
- Explain why each new dependency is needed.
- For changes to the render loop or simulation step, include measurements from the same workload before and after.

## Pull requests

Keep each PR focused on one feature or fix. Fill in the [template](.github/pull_request_template.md).
Write the summary and motivation for users, including where to find the feature and whether it starts enabled.
Link the issue or explain why no issue was needed. We use these sections and screenshots to draft release notes.

Group changes and checks by area. List the commands you ran, results, manual steps, test environment and remaining
risks. Remove sections that do not apply. Ask for the `build` label if you need a Windows executable to test.
Wait for CI to pass. A maintainer will merge the PR.

## Versioning and license

We use Semantic Versioning. During the 0.x series, features increment the minor version and fixes increment the patch.

Contributions are licensed under the [Apache License 2.0](LICENSE). No separate contributor agreement is required.

## Desktop imports

Use `@/` across directories and relative imports inside a feature. Import features through `@/features/<name>` in windows. Compose multiple features in a window and keep shared components independent of features.

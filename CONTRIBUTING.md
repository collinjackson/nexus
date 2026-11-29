# Contributing to Nexus Desktop

Nexus Desktop is open source and maintained by the Nexus engineering team. This guide says how the project takes
changes, how to set up, what we expect in a pull request, and how to sign your work.
By taking part you agree to follow the [Code of Conduct](CODE_OF_CONDUCT.md).

## Who can contribute

Anyone can read, build, fork and change this code under the [MIT license](LICENSE). Work on your fork as you like.

Only Nexus maintainers open pull requests here. Issues and Discussions are turned off. We do not take outside pull
requests, issues or feature requests at this time.

- To report a security problem, follow [SECURITY.md](SECURITY.md). It is the one channel open to everyone, and it is
  private.
- The rest of this guide is for maintainers, and for anyone who builds or changes a fork.

## Set up

Follow "Build from source" in the [README](README.md). Then run the app in the `fast` profile:

```sh
cargo +1.97 run -p nexus-desktop-gpui --locked --profile fast
```

These settings help while you work:

- `CARGO_PROFILE_DEV_DEBUG=0` turns off debug info. It fills a lot of disk for this crate.
- `CEF_PATH=$HOME/.cache/nexus-cef` shares one CEF download between checkouts.
- `NEXUS_BUILD_SHA=local` avoids rebuilds when the commit changes.

A guide for where code goes, how state moves, and the rules that keep frames cheap will come later.
Until then, follow the patterns in the code next to your change.

## Tests and checks

Run these before you push:

```sh
cargo fmt --check
cargo test --locked
cargo clippy --locked --all-targets
```

Run the first two before you open a pull request. Pull requests run the repository's checks, so keep them green.
The crate is not clippy-clean yet, so add no new warnings.
GPUI tests use `TestAppContext` and run without a display. `apps/desktop/src/pages/ui_tests.rs` and `apps/desktop/src/motion/mark.rs` show the pattern.

Every fix lands with its test. For a bug fix, write a test that fails before your change and passes after it.
For a feature, add tests for the behavior you add. If a change cannot be tested, say why in the pull request.

## Style

- Run `cargo fmt`. The repository's `rustfmt.toml` sets the rules.
- Put logic that has no UI (sorting, labels, parsing, defaults) in a plain function with unit tests, not in `render`.
- Keep `render` cheap. It builds elements and does no heavy work.
- Log errors. Do not discard a `Result` with `let _ =`.
- In comments, docs and commit messages, use plain, short sentences.

## Sign your work (DCO)

We use the [Developer Certificate of Origin](https://developercertificate.org/), version 1.1. It says you wrote the change,
or you have the right to submit it under this project's license. You do not sign a separate agreement.

Add a sign-off line to every commit:

```sh
git commit -s -m "fix: describe the change"
```

This adds a line like the one below, using your `user.name` and `user.email`:

```text
Signed-off-by: Your Name <you@example.com>
```

Use your real name. A pull request with unsigned commits cannot be merged.
To fix commits you already made, run `git rebase --signoff main` and force-push your branch.

By contributing, you agree that your contribution is licensed under the [MIT license](LICENSE).

## Pull requests

Only maintainers can open pull requests (see "Who can contribute").

1. Create a branch from `main`. Give it a neutral name: no internal ticket ids.
2. Make one focused change. Small pull requests get reviewed faster.
3. Add or update tests, and run the checks above.
4. Update the docs if behavior changes.
5. Open a pull request and fill in the template. Say what changed, why, and how you tested it.
6. Another maintainer reviews it. Answer comments by pushing more commits to the same branch.
7. When it is approved and the checks pass, it is squash-merged.

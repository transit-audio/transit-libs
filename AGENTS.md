# Working on Transit Libraries

Read the affected crate's README, AGENTS.md and relevant decisions before editing.
Keep changes focused and give each public API a runnable example.
Keep libraries usable without the Transit application, desktop services or a sibling checkout.
Use `MIT OR Apache-2.0` for workspace packages. Preserve upstream credits and license notices.

For imports, record the source commit, file mapping, modifications and test results.
Separate behavior changes from the import. Keep reference data and its generation instructions together.
Check the packaged crate in an unrelated Cargo project with its own lockfile and profiles.
Report the targets, features and checks actually run. Distinguish compilation from execution.

Follow [CONTRIBUTING.md](CONTRIBUTING.md) and the [Transit agent workflow](https://github.com/transit-audio/transit/blob/main/docs/contributing/agents.md).
Commit by explicit pathspec. Never use `git add -A`. Do not add attribution,
co-author or tool lines anywhere in commit messages, including trailers. Preserve the contributor's configured Git identity.

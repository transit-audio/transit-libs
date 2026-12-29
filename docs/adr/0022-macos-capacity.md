# 0022 · Schedule native verification by candidate tree

Extends [0004](0004-verification.md) and [0011](0011-execution-checks.md).
The compiler, platform and execution requirements remain in force.

A PR revision currently queues four macOS jobs. A later revision can
supersede all four. Hosted acquisition failures also cost queue time.
Keep stable macOS and every Linux and Windows job on ordinary PRs. Run
both macOS 1.90 jobs once the candidate is ready, before landing. A
manual full run remains the default for standalone candidates and
includes the additional numerical studies. A push to main still runs
both compilers. Never use that push as missing pre-merge evidence.

Compare the actual checked-out Git tree across runs. A PR head SHA alone
does not identify its merge with the base. Require successful matching
jobs from both workflows before landing. If a merge changed the tree,
qualify that exact integration tree. Only a complete manual run of each
workflow can qualify a standalone candidate. Branch protection does not
enforce this procedure. A green PR by itself is insufficient.

Only explicitly listed, repository-level prose can skip native jobs.
Compare the entire Git diff without rename detection. An empty diff,
unknown base or mixed change retains qualification. Run the repository
checks on Linux even for prose. Keep all package files, ADRs, generated
graphs, fixtures, configuration and tooling in scope. Some READMEs supply
compiled Rust examples. Recheck the allowlist if new tools consume prose.

A broad Markdown glob risks missing package inputs. GitHub event path
filters can truncate the file list. Repeating the whole matrix at landing
would spend more runner time for a one-update PR. Deferring 1.90 until
after merge would allow an unqualified revision to land.

Two workflows and one final revision cost four macOS jobs before merge
as before. Each earlier PR update saves two. An eligible prose change
saves all four per event. Queue time and cancellation
rates require separate live observation. Reopen for missing checks,
changed workflow names or targets, or if scheduling overhead offsets
the reduction. See [Contributing](../../CONTRIBUTING.md) for the procedure.

## macOS runner selection

Use `macos-latest` for both compilers in both workflows. This follows
[GitHub's stable image](https://github.com/actions/runner-images) through
image retirements. A fixed image would require periodic label migrations.
The supported target remains native Apple ARM64. Require the Rust host
check in verification and run the DSP probe with an explicit expected
architecture on every comparison job. A changed label must never skip it.

Qualify the new tree with both workflows. Prior job labels cannot satisfy
the gate. Record the actual image from job logs when comparing runs, since
the alias can change during rollout. Revisit the pin if the image stops
supporting either compiler or the native target.

## Rollout evidence

For the 24 hours ending 2026-12-23 20:57:57 UTC, the five PR revisions
including #19, #20 (two revisions), #21 and #25 requested 20 initial
macOS jobs. Replaying those paths gives eight routine jobs. Three final
non-prose candidates would add six more before landing, for 14 total.
This projection excludes retries, pushes and manual studies.

Across all events, 156 macOS job records created in the window included
25 carried results whose execution ended before the new job record was
created. Of 131 fresh attempts (84 initial and 47 retries), 44 succeeded,
67 had explicit hosted
acquisition failures and 20 were manually cancelled (one after starting).
Two manual cancellations overlapped a newer revision on the same branch
and workflow. That alone does not establish the cancellation reason.

Repeat on a comparable 24-hour window after rollout. Fetch all attempts
and job annotations, including retries of older runs. Record the event,
workflow, revision, compiler and runner. Separate automatic supersession,
manual cancellation, explicit acquisition failures and unknown causes.
Compare attempts per PR revision and per landed tree. Successful jobs had
a median 766 seconds from creation to reported start. Acquisition failures
had a median 1,267 seconds from creation to cancellation. Report these
separately. Neither duration isolates organization concurrency from hosted
capacity. Do not infer a queue improvement from the job count alone.

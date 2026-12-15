# 0008 · Select tests by affected crate

The full matrix runs the resampler frequency sweep twice per profile set,
once in the workspace and again in its unpacked archive. Changes confined
to FFT do not exercise the reader. A directory filter alone would miss
reader changes inherited from portable math.

On branch pushes compare the branch with its merge base on main. On pull
requests compare the tested merge with its base. Count both sides of a
rename. Start with packages containing changed files, then follow every
dependency edge to its consumers in the [checked graph](../architecture/dependencies.md).
Run the affected tests and isolated consumers on the same OS and compiler
matrix. Package all workspace crates so version resolution still works.

Keep full verification on main, tags, manual runs, shared tooling, manifests,
lockfiles, unknown paths and missing history. Repository Markdown outside
packages needs only the policy checks. Package Markdown can include
doctests and selects the package. Local verification stays unchanged.

This extends [0004](0004-verification.md). No library or caller changes.
Exercise the selector with renames, transitive dependencies, unknown files
and documentation. Revisit if an omitted package fails on main, if inputs
cross package directories or if CI starts testing a different merge tree.

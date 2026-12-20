# Working on Transit Libraries

Read this file, each enclosing domain's instructions, the package instructions,
affected READMEs and applicable decisions in order. Children may strengthen rules.
A relaxation needs a superseding ADR at the scope that owns the rule.

- Follow [Contributing](CONTRIBUTING.md) and the [repository decisions](docs/adr/README.md).
  Consult [engineering guidance](docs/architecture/engineering-guidance.md) as needed.
  Require an independent consumer and a coherent API before adding a package.
  Direct dependencies toward primitives. No application, engine, UI, project model,
  desktop service or sibling checkout may be required.
- Apply the [numerical contract](docs/architecture/numerics.md) in every domain.
  Preserve documented bits, error bounds and input domains as public API.
  Supply runnable examples and regression tests for public capabilities.
- Keep production Rust safe. Review every direct, optional, build and transitive
  dependency for necessity, features, licensing and numerical behavior. Keep
  reference implementations and instrumentation development-only.
- Before changing boundaries, dependencies, guarantees, supported targets,
  allocation, arithmetic order, dispatch or release rules, write an ADR in the
  owning docs/adr directory. Record context, alternatives, consequences, evidence,
  migration and reopening criteria. Link superseded decisions both ways.
- Version packages independently. Preserve both license texts, upstream credit
  and notices under `MIT OR Apache-2.0`. No publication without explicit approval.
- Run the checks below for implementation changes. Report actual commands,
  compiler, targets, features, failures and skipped checks. Separate compilation
  from execution. For documentation, verify links, paths and whitespace.

## Local verification

From the repository root with Rust 1.90 or later, rustfmt, Clippy and Python 3,
use the following commands as the workspace and CI tooling land.

```sh
python tools/check.py
cargo fmt --all -- --check
cargo check --workspace --all-targets --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo test --workspace --locked --release
cargo doc --workspace --no-deps --locked
cargo check --workspace --lib --target thumbv7em-none-eabihf --locked
```

Install the ARM target with `rustup target add thumbv7em-none-eabihf`.
Run affected packages separately with `cargo test -p PACKAGE` and perform the
[consumer checks](docs/adr/0004-verification.md). For imports also follow the
[parity checklist](docs/math-import.md).

Commit only explicit paths. Never use `git add -A`. Preserve configured Git identity.
Omit attribution, co-author and tool lines throughout commit messages and trailers.

# 0001 · Domains and packages

A flat workspace couples discovery to directory depth. Use a virtual workspace
with resolver 3, explicit members, edition 2024 and Rust 1.90. Domains may nest
and carry shared documentation without Cargo manifests. Only package directories
declare libraries. Avoid umbrella re-exports. Prefer a module until an independent
consumer needs a coherent, separately testable and versionable capability.

Check every manifest against membership and classification. Revisit when a new
domain or distribution model cannot fit these rules.

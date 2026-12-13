# Numerical decisions

Start with [Transit ADR 0055](https://github.com/transit-audio/transit/blob/95fdb46a67ac44a7da0a510f4e645a7d28f361fd/docs/adr/0055-portable-math.md)
and its gain amendment. Write standalone decisions for the backend and reproducibility,
gain rounding, and FFT order and storage. Keep host thread management, mixer routing,
project compatibility and device budgets in Transit.

Each record should state its status, context, decision, alternatives, observable
consequences, verification and conditions for reopening. No decisions have been accepted here yet.

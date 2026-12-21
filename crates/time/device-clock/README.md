# transit-time-device-clock

The [measurement contract](docs/adr/0001-contract.md) covers conversion
between device frame ordinals and monotonic host timestamps. The caller
supplies observations and keeps control of stream lifetime and recovery.

Extraction is approved. This directory records the contract ahead of
implementation. It is not yet a Cargo package or an adoption target.

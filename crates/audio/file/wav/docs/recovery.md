# WAVE process-failure qualification

[Decision 0036](../../../../../docs/adr/0036-wave-binding.md) assumes a
surviving coherent local system. The store must retain completed writes,
provide independent evidence and maintain exclusive access. An interrupted
overwrite may leave each initialized byte old or new. CRC-32C checks a
record body only. No payload integrity or power-failure claim follows.

## Capacity

Use the [plain writer budgets](../README.md) for audio. In addition to the
audio header, initialization writes two zero slots, a body and a marker
(four calls, 291 bytes). A nonempty append writes a body and marker
(97 bytes), plus a one-byte clear on reuse. Empty submissions never publish.
The fixed progress storage is two separate 97-byte regions. The worst-case
cumulative transfer reservation for N possible frames is 4 + 3N calls
and 291 + 98N bytes, calculated in u128. This allows one frame per append.
It is a work budget, not disk occupancy. Choose a real frame limit.
Budget readback, external evidence and installation separately.

Recovery reads at most 194 slot bytes. For a payload of B bytes and a
header of H bytes, the driver reads B bytes twice from the source and
writes and compares H + B + (B mod 2) bytes in the destination. Strict
inspection by the adapter adds work. Provide at least two scratch bytes.
Each payload pass advances by up to half the scratch length, capped at
65,536 bytes. A short positive read retries only the missing suffix.
An incomplete destination can be replaced and recovery restarted.
No reads of a preallocated audio suffix are needed.

## Author separation

Separate author sessions received frozen requirements for implementation
and independent tests. The protocol pair received the same specification.
For the store interface the implementation packet included the existing
plain writer module. Its test packet included public declarations only.
The coordinator checked logged commands and paths before integration.
The public test author also listed agent names and running status once.
That response contained no source, messages or test results. No other
project, network or reference code was read. Separation was by instruction
and audit. Packet SHA-256 values follow.

| Packet | SHA-256 |
| --- | --- |
| Record core and oracle | `ab3371a833fcbd03e7a868b69712a62f4658675b171725c7fd7e32c1094cafcf` |
| Store implementation | `c8d1af3c75730151859eb389b198ea654f56ebea3c81cceaa4a38c6469226f39` |
| Public tests | `7fd11e91a3550991ba9327fab273974d16f0dd6943d5400c4992d33798ffeaab` |

## Reproduction and limits

~~~sh
cargo test --locked -p transit-audio-file-wav --lib recovery
cargo test --locked -p transit-audio-file-wav --test recovery
~~~

The [record oracle](../src/writer/recovery/records/pins.rs) checks wire
bytes, interrupted transfer prefixes, adjacent transaction constraints
and independent history. The [public tests](../tests/recovery.rs)
exercise transfers, creation and recovery against a scripted store.
Digest verification and inspection responses are simulated there.

A separate Windows x64 experiment used unbuffered application writes
through ordinary local file handles, with no persistence barrier.
Record three blocks of three mono PCM24 frames at 48 kHz, integer codes
1 through 9. Use slot bases 0 and 128 and a 16-byte recovery buffer.
Terminate a child process immediately after each successful write or
creation confirmation, before returning to the caller. The first five
cuts precede creation confirmation. For cuts 6 through 20 the expected
frame count increases by three at checkpoints 9, 13 and 17. Recover in
a new process. Check the exact payload, pad, strict inspection, lengths
and unchanged source objects. Repeat with a stale destination and kill
at each destination write and length change before retrying.

All 20 recording and 74 reconstruction interruptions met those checks
on Rust 1.99.1. The test controller supplied identity and continuity
facts. This qualifies neither a particular recording adapter nor host
restart, registry persistence, installation or retirement. Test those
separately before adoption.

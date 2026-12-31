# 0028 · Bounded publication of fixed words

Accepted. [Realtime publication](../../crates/realtime/publish/README.md)
adds no Cargo dependencies. The opt-in `arc` feature accepts an existing
shared handle from alloc. Default builds have no allocator requirement.

## Two operations

A replaceable snapshot serves state. One terminal fact ends a generation.
Neither carries every recurring edge. A changed identity reveals an
update but intermediates can be lost. Use an ordered queue if they matter.
Five snapshot users need 2, 3, 12, 14 and 19 words. A terminal user has
one three-word producer competing against a payload-free close. Limit
both payloads to compile-time sizes 1 through 19 u64 words. Revisit
before widening. Keep encoding, age, progress hints and identity checks
in the caller. This supersedes no existing API.

Both use const-initializable caller storage, safe Rust, no_std, no
allocation or waits. Every shared word, including every payload word,
uses sequentially consistent atomics. No plain storage races. Roles are generic over a shared handle supplied by
the caller. Require stable identity and shared ownership through drop.
Accept references including static references and the caller's Arc to
storage via a sealed handle interface. Unrestricted Deref + Clone alone
would let safe code redirect a writer to different storage after claim.
Use borrowed handles without an allocator. The optional Arc adapter
takes an existing handle by value and never allocates. The application
owns allocation, cloning and final destruction off the callback.

Each unique role has its own sequentially consistent claim flag on the
storage. Acquire once with a strong false-to-true compare-exchange,
return no role if busy. A non-clonable guard owns the handle. Drop
releases only that flag, preserving the sequence, generation and data.
A forgotten guard prevents reassignment. Readers share storage without
claim. Role acquisition and release are setup operations. No ticket
reuse or counter wrap.

## Snapshot

One non-clonable writer. Both publish and publish_empty require mutable
access to it. Initial sequence zero is empty. From even sequence s
publish s+1, then a presence word and all N payload words for a value,
then s+2. Clearing publishes absence with the same protocol, leaving
old payload inaccessible. Return the completed sequence. Refuse before
the first store on exhaustion after 2^63−1 publications including clears.
The last completed publication remains readable. Budget one sequence
load and at most N+3 stores.

Read takes an explicit 1–16 attempt budget checked before access.
On odd sequence discard the attempt. Otherwise load presence, copy N
words only if present and reload sequence in **both** cases, including absence. Equal even values return
value or empty with that sequence. Otherwise discard the copy. After
the last failed attempt return contended, without data. No spin hint or
sleep. One or two attempts on callback paths, up to sixteen on control.
At most N+3 loads per attempt. Zero payload is a valid present value.
An interrupted writer can leave all future reads contended. Never
convert contention to empty. Validate cached generation and age.

Two matching even observations in the single total order exclude a
sequence change between them. Every payload modification lies between
the writer's odd and next even store. Writer exclusivity is necessary:
two writers starting at s could both publish s+2 around a torn copy.

## Generation-keyed terminal slot

Independent role claims give one non-clonable owner for open and payload-free close,
one non-clonable payload holder for claim and shareable readers.
Mutations require mutable access to the respective role. The holder
keeps the same area over successive generations. Moving its right
transfers exclusivity. Never issue a fresh right merely on reopen.

- One atomic control word packs a positive 62-bit generation and two
  low bits for pending (1), won (2) or closed (3). Zero is unopened.
  The owner opens only from unopened or a terminal state with a strictly
  greater generation. Reject pending replacement, zero, overflow and
  reuse unchanged. After the greatest generation no reopening. One load
  and one store suffice because only the owner opens and a terminal
  state cannot be claimed. The caller must finalize the previous result
  first. Opening once gives the single-lifetime case.
- Claim **must** load and check exactly (g,pending) before writing.
  Mismatch loses without touching payload. Otherwise fill all N words
  and attempt one strong compare-exchange from (g,pending) to (g,won).
  Close tries one strong compare-exchange from (g,pending) to (g,closed)
  with no payload. Invalid generations refuse before packing. No retry.
  The exchange decides the winner. There is no intermediate ownership
  state to stall a close.
- Read(g) loads control. Mismatch or unopened returns stale. Pending
  and closed are direct results at this load. On won, copy N words and
  reload control. Equal returns won with the copy. Unequal discards the
  copy and returns stale. One attempt, at most N+2 loads.
- A close can beat an in-flight producer. Its later stores are harmless
  because closed publishes no payload and that same exclusive producer
  must overwrite every word before any subsequent win. Even after an
  intervening reopen the stale exchange cannot match. Conversely a
  repeated claim after winning must fail the precheck, or it could
  corrupt the winner without changing control. A later generation's
  stores follow the reopen in total order, so the recheck prevents an
  old reader returning mixed generations. No generation can recur.

A win does not simultaneously validate a separate clock fence. Carry
the observed identity for the caller to validate where required.
Neither slot provides process persistence. Defer multiple payload
contenders until a consumer exists.

## Targets and evidence before callback use

Expose operations only on x86-64 and AArch64 with target_has_atomic
equal to "64". Else compile with these items absent, including Thumb.
No emulation by lock or critical section. Qualify snapshot loads and
stores as wait-free only after inspecting emitted code on each supported
target and profile. Terminal exchange is lock-free. Require confirmation
of single-instruction CAS on x86-64 and LSE-enabled AArch64. Baseline
AArch64 can retry internally on failed exclusive stores. One source
attempt is then no hard instruction bound. Reject hidden lock helpers,
unverified outlined calls or load/store retry loops. No wall-time claim.

1. Compile the actual protocol against substitutable test atomics.
   Exhaust sequentially consistent interleavings with two-word records,
   two readers, two attempts, two or three writes and a clear, three-bit
   sequence exhaustion, and a writer suspended at each step. Require
   whole publications, monotone observations per reader and contention
   only for overlapping writes, including suspended odd intervals.
   For terminal use owner, producer and stale reader across reopen.
   Cover stop before exchange, close between precheck and stores,
   repeated claims, delayed exchanges, stale readers and exhaustion.
2. Require compile-fail controls for cloning or fabricating write rights.
   Model simultaneous acquisition of each role (one winner until drop)
   and reacquisition continuing the prior sequence or generation.
   Omit the empty-branch reload as a mutant: a reader sees a value's
   sequence then absence during clear and returns a false empty pair.
   Mutants must expose two writers, omitted validation, payload before
   odd, wrap, reused area, absent claim precheck and omitted terminal
   recheck. Any weaker ordering needs a separate weak-memory argument
   and review. Sequential interleavings alone cannot qualify it.
3. Support with native stress at 1, 2, 4 and more readers. Check
   disassembly and the [target matrix](../architecture/numerics.md).
   Measure tails against existing consumers for 12-word reads at 1,
   2 and 16 attempts under idle, continuously writing and stalled
   writers. Measure 2-word writes and actual fill width once established.
   Report regressions before use. Migrate separately with two-thread
   tests and round trips for each encoding. Reopen if lifetime, width,
   progress or target assumptions fail.

# 0001 · Coefficient contract

Stereo control, export and monitoring need coefficients without any mixer
state. Follow the [domain decision](https://github.com/transit-audio/transit-libs/blob/main/crates/audio/docs/adr/0002-pan.md).
This partial contract does not select a calibrated exponent or a rule between
generic and separated surround pairs. Reject such matrices before returning
any coefficients. Reopen when these decisions have independent evidence.
No change to existing gain users. Compare a whole path before migrating.

## Stereo

Position is binary32, positive right. NaN and signed zeros select center.
Clamp overshoot including infinities. The ends are literal unity and positive
zero. Balance keeps the near gain at unity and rounds 1 − |p| once for the far
gain. Constant power uses portable binary64 cosine and sine of (1 − |p|)π/4
for near and far then rounds once to binary32. Center is the literal nearest
binary32 to 1/√2 (h). Swap by sign. No contraction or approximation tier.
Require nearest-even arithmetic, monotonicity and bitwise mirror over every
position. Check against independent high precision within one binary32 step
on the reference corpus. Measure per-call cost against the existing gain law.

## Channel order

The 27 named layouts have explicit order. Never select by channel count.
[WAVE bit positions](https://learn.microsoft.com/en-us/windows-hardware/drivers/ddi/ksmedia/ns-ksmedia-waveformatextensible)
are zero-based ordering keys. L/R 0/1, C 2, LFE 3, generic or rear 4/5,
inner 6/7, center surround 8, side 9/10, top front 12/14, top rear 15/17.
Wide has no bit and precedes side. Top middle has no bit and comes last.
Some files use side bits for generic surrounds, changing mask interpretation
and potentially order for 6.x and cinema layouts. Distinguish cinema inner
fronts from 7.x side channels. This is a crate convention, not a file mask.

## Destination rows

[ITU-R BS.775-4, Annex 4 table 2](https://www.itu.int/dms_pubrec/itu-r/rec/bs/R-REC-BS.775-4-202212-I%21%21PDF-E.pdf#page=10)
supplies the three-front, two-surround reductions to mono, stereo, three
fronts, three fronts plus one surround and quad. Interpret 0.7071 as h and
the single surround as center surround. Other cases are house extensions.
Use the first matching rule for each column. Never chain reductions.

1. Exact matches unity. Drop unmatched LFE. Other unused entries positive zero.
2. Mono takes h from fronts, inner, wide and center surround, half from other
   surrounds and heights. Center already matches.
3. Missing center splits between fronts at h each. Inner and wide go at unity
   to the same front. Center surround splits to rears or generic surrounds at
   h each, otherwise to fronts at half each.
4. Generic versus separate surround conversion is unavailable. Other unmatched
   surrounds feed a sole center surround at h or their own front at h.
5. Unmatched heights stay on their side. Middle splits to top front and rear
   at h each. Front and rear each feed top middle at h. With no height layer,
   use h to front for top front. For middle and rear prefer side and rear
   respectively, then generic surround, then front, all at h.

Build using one destination index and one pass over source speakers.
Bound storage at 16 by 16 binary32 coefficients plus dimensions. No heap.
Test every pair by basis column, order, mirror, identity, LFE, stereo fold
and signed zeros. A missing decision must never produce a partial matrix.

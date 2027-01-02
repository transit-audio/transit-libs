# 0005 · Observe delivered source samples

Extend [0001](0001-contract.md) under workspace decision `docs/adr/0023-source-observations.md`.
Use the PCM report in the frame loop. Re-reading input could lose staged
frames. Scanning output later would require an extra pass. The ordinary
reader retains the [contiguous paths](0002-contiguous.md). Reporting uses
the incremental path with the same padding and progress rules.

After the [revision check](0007-revision.md), check record count before
any changes. Reserve one work unit per channel
for clearing before resetting progress. If either check fails both progress
and reports remain unchanged. Otherwise overwrite reports even on failure.
Charge the usual window and byte costs and reserve one extra work unit per
channel before accepting bytes that would complete a frame. If that extra
work cannot fit, do not consume the fragment. Commit the extra charge only
when classifying. Never report a rejected or incomplete frame. Count only
frames delivered by this call and record absolute positions after seeks.

Signed codes contribute their exact magnitude divided by 2^(precision - 1).
Classify original float words. No narrowing, sanitizing or substitution.
Inspection alone is unexamined. No migration required. Check strict refusal,
split reads, exhaustion, raw identity and cost before adoption. Revisit if
measurement justifies specialized reporting loops.

## Contiguous reporting

Amend the incremental-only choice above. In an initial 64-frame stereo
comparison the reporting float32 reader took over 800 ns against about
51 ns without reporting on Windows x64. Avoid staging each complete
frame. For padding-free contiguous blocks with no pending fragment, probe
both byte and classification costs on a copy before delivery. If either
does not fit, retain incremental progress and refusal order. Keep the
incremental path for staged reads. Do not change words or charges.
Recheck with staged, budget-limited and ordinary reads.

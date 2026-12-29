# 0002 · Count exclusions on request

Extend [0001](0001-contract.md). A zero peak alone cannot distinguish an
empty slice from an all-excluded slice. Offer a separate report with the
same maximum and a count of excluded words. One pass uses constant storage.
The count fits usize because it cannot exceed the slice length.

A second traversal reads the input twice. Making every caller count would
change the cost of the original scan. Leave that scan intact. Callers needing
the count can opt in. Compare both results bitwise, check counts against
a floating predicate and benchmark both paths. Revisit for a demonstrated
need for more statistics.

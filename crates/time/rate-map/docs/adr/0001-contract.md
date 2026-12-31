# 0001 · Render coordinates

Implement [0026](../../../../../docs/adr/0026-rendered-crossings.md) and
[0030](../../../../../docs/adr/0030-played-history.md) as safe core-only
operations. The caller passes exact grid thresholds and retains revisions.
This avoids a second tempo implementation and keeps crossing independent
of application policy. No automatic migration. Require exact oracle replay,
capacity and native cost checks. Reopen on incompatible clock grids.

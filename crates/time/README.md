# Time

[Timecode](timecode/README.md) maps signed sample positions to elapsed frame
numbers and labels. [Musical time](musical/README.md) converts between
ticks and frames using an immutable table prepared off the audio thread.
An optional [meter grid](musical/docs/adr/0005-meter.md) adds signed
bars, beats and a walk over explicit timing changes.
Tempo authority, revision publication, synchronization and packet formats
belong to callers. See the [domain decisions](docs/adr/README.md).

[Device clock measurement](device-clock/README.md) maps ordinals on
one device stream to monotonic host timestamps and back.
[Rendered spans](rate-map/README.md) track the positions actually played.

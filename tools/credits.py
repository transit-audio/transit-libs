"""Check reviewed attribution independently of the files being packaged."""
import hashlib

PROJECT = {
    "LICENSE-MIT": "4e235bcfe8f9c6802435b4c5e12b489c91b11b0ea85ccd87e3f5c11b9a835cd7",
    "LICENSE-APACHE": "c71d239df91726fc519c6eb72d318ec65820627232b2f796219e87dcf35d0ab4",
    "NOTICE": "22ac5bfa02c439fb0ad1342506b2591a05a7968497a4f4f79823094095f9f1c3",
}
MATH = "95fdb46a67ac44a7da0a510f4e645a7d28f361fd/crates/math"
READER = "bb7ccf56619dc34f5ad1c6dfa6c91591b1712aed/crates/resample"
SOURCES = {
    "transit-math-portable": MATH,
    "transit-math-fft": MATH,
    "transit-audio-gain": MATH,
    "transit-audio-resample": READER,
}


CONTRACTS = {
    "transit-audio-pan": "docs/adr/0001-contract.md",
    "transit-realtime-publish": "docs/adr/0001-contract.md",
    "transit-audio-delay": "docs/adr/0001-contract.md",
    "transit-audio-file-aiff": "docs/adr/0001-contract.md",
    "transit-audio-file-flac": "docs/adr/0001-contract.md",
    "transit-audio-file-wav": "docs/adr/0001-contract.md",
    "transit-audio-peak": "docs/adr/0001-contract.md",
    "transit-midi-file": "docs/adr/0001-contract.md",
    "transit-midi-clock": "docs/adr/0001-contract.md",
    "transit-time-rate-map": "docs/adr/0001-contract.md",
    "transit-midi-notes": "docs/adr/0001-contract.md",
    "transit-audio-pcm": "docs/adr/0001-contract.md",
    "transit-time-musical": "docs/adr/0001-contract.md",
    "transit-time-device-clock": "docs/adr/0001-contract.md",
    "transit-time-timecode": "docs/adr/0001-boundaries.md",
    "transit-audio-smoothing": "docs/adr/0001-contract.md",
    "transit-audio-biquad": "docs/adr/0001-contract.md",
    "transit-audio-loudness": "docs/adr/0001-contract.md",
}


def check(name, directory):
    expected = PROJECT
    present = {p.name for p in directory.iterdir()
               if p.name.startswith(("LICENSE", "NOTICE", "UPSTREAM-"))}
    if present != expected.keys():
        raise ValueError(f"{name}: unexpected or missing credits {present ^ expected.keys()}")
    for filename, digest in expected.items():
        if hashlib.sha256((directory / filename).read_bytes()).hexdigest() != digest:
            raise ValueError(f"{name}: review changes to {filename}")
    if name in CONTRACTS:
        source = CONTRACTS[name]
        if not (directory / source).is_file():
            raise ValueError(f"{name}: missing boundary contract")
    else:
        source = f"https://github.com/transit-audio/transit/tree/{SOURCES[name]}"
    if source not in (directory / "README.md").read_text(encoding="utf8"):
        raise ValueError(f"{name}: missing project acknowledgment")

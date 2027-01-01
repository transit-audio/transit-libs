# Package dependencies

Arrows point from dependencies to their direct consumers. Rectangles are
workspace crates. Rounded nodes are external packages.

## Production

Tier 0 has no internal production dependencies. Each consumer sits one tier
above its highest internal dependency. External packages are shown separately.

~~~mermaid
flowchart LR
    subgraph external["External"]
        n0(["libm 0.2.16"])
    end
    subgraph tier0["Tier 0"]
        n1["transit-audio-biquad"]
        n2["transit-audio-delay"]
        n3["transit-audio-file-flac"]
        n4["transit-audio-file-wav"]
        n5["transit-audio-pcm"]
        n6["transit-audio-peak"]
        n7["transit-audio-smoothing"]
        n8["transit-math-portable"]
        n9["transit-midi-clock"]
        n10["transit-midi-file"]
        n11["transit-midi-notes"]
        n12["transit-realtime-publish"]
        n13["transit-time-device-clock"]
        n14["transit-time-musical"]
        n15["transit-time-rate-map"]
        n16["transit-time-timecode"]
    end
    subgraph tier1["Tier 1"]
        n17["transit-audio-file-aiff"]
        n18["transit-audio-gain"]
        n19["transit-audio-loudness"]
        n20["transit-audio-pan"]
        n21["transit-audio-resample"]
        n22["transit-math-fft"]
    end
    n0 --> n8
    n5 --> n17
    n8 --> n18
    n8 --> n19
    n8 --> n20
    n8 --> n21
    n8 --> n22
~~~

## All dependencies

Dotted arrows mark development dependencies. Build dependencies carry
a build label.

~~~mermaid
flowchart LR
    n0(["autocfg 1.5.2"])
    n1(["libm 0.2.16"])
    n2(["num-complex 0.4.6"])
    n3(["num-integer 0.1.47"])
    n4(["num-traits 0.2.19"])
    n5(["primal-check 0.3.4"])
    n6(["rustfft 6.4.1"])
    n7(["stats_alloc 0.1.10"])
    n8(["strength_reduce 0.2.4"])
    n9["transit-audio-biquad 0.1.0"]
    n10["transit-audio-delay 0.1.0"]
    n11["transit-audio-file-aiff 0.1.0"]
    n12["transit-audio-file-flac 0.1.0"]
    n13["transit-audio-file-wav 0.1.0"]
    n14["transit-audio-gain 0.1.0"]
    n15["transit-audio-loudness 0.1.0"]
    n16["transit-audio-pan 0.1.0"]
    n17["transit-audio-pcm 0.1.0"]
    n18["transit-audio-peak 0.1.0"]
    n19["transit-audio-resample 0.1.0"]
    n20["transit-audio-smoothing 0.1.0"]
    n21["transit-math-fft 0.1.0"]
    n22["transit-math-portable 0.1.0"]
    n23["transit-midi-clock 0.1.0"]
    n24["transit-midi-file 0.1.0"]
    n25["transit-midi-notes 0.1.0"]
    n26["transit-realtime-publish 0.1.0"]
    n27["transit-time-device-clock 0.1.0"]
    n28["transit-time-musical 0.1.0"]
    n29["transit-time-rate-map 0.1.0"]
    n30["transit-time-timecode 0.1.0"]
    n31(["transpose 0.2.3"])
    n0 -->|build| n4
    n1 --> n22
    n2 --> n6
    n3 --> n5
    n3 --> n6
    n3 --> n31
    n4 --> n2
    n4 --> n3
    n4 --> n6
    n5 --> n6
    n6 -.->|dev| n21
    n7 -.->|dev| n19
    n7 -.->|dev| n21
    n8 --> n6
    n8 --> n31
    n17 --> n11
    n22 --> n14
    n22 --> n15
    n22 --> n16
    n22 --> n19
    n22 --> n21
    n31 --> n6
~~~

## Reuse the graph

[Download the JSON](dependencies.json) for a charting library. Each node
has a versioned ID, a `production` flag and a `tier` (null for external packages).
Each link runs from a dependency (`source`) to its consumer (`target`).
The graph combines all targets and features from the locked workspace.
The JSON retains platform conditions and resolved features. A single
consumer may enable fewer features.

Run `python tools/dependency_graph.py` from the repository root after
dependency changes. Commit the README, this page and the JSON. `python tools/check.py`
checks them against Cargo metadata.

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
        n1["transit-math-portable"]
        n2["transit-time-timecode"]
    end
    subgraph tier1["Tier 1"]
        n3["transit-audio-gain"]
        n4["transit-audio-resample"]
        n5["transit-math-fft"]
    end
    n0 --> n1
    n1 --> n3
    n1 --> n4
    n1 --> n5
~~~

## All dependencies

Dotted arrows mark development dependencies. Build dependencies carry
a build label.

~~~mermaid
flowchart LR
    n0(["autocfg 1.5.1"])
    n1(["libm 0.2.16"])
    n2(["num-complex 0.4.6"])
    n3(["num-integer 0.1.47"])
    n4(["num-traits 0.2.19"])
    n5(["primal-check 0.3.4"])
    n6(["rustfft 6.4.1"])
    n7(["stats_alloc 0.1.10"])
    n8(["strength_reduce 0.2.4"])
    n9["transit-audio-gain 0.1.0"]
    n10["transit-audio-resample 0.1.0"]
    n11["transit-math-fft 0.1.0"]
    n12["transit-math-portable 0.1.0"]
    n13["transit-time-timecode 0.1.0"]
    n14(["transpose 0.2.3"])
    n0 -->|build| n4
    n1 --> n12
    n2 --> n6
    n3 --> n5
    n3 --> n6
    n3 --> n14
    n4 --> n2
    n4 --> n3
    n4 --> n6
    n5 --> n6
    n6 -.->|dev| n11
    n7 -.->|dev| n10
    n7 -.->|dev| n11
    n8 --> n6
    n8 --> n14
    n12 --> n9
    n12 --> n10
    n12 --> n11
    n14 --> n6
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

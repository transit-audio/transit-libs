# Six-channel loudness and memory placement

[Issue 4](https://github.com/transit-audio/transit-libs/issues/4) asked whether
a slow six-channel measurement came from a scalar tail. On a Ryzen 5 5600X,
all four compiler and OS combinations showed a different repeatable risk.
At **three of 512** possible eight-byte offsets within a 4 KiB page, the
current meter took over twice the previous time to accumulate six channels.
At every other offset the paired median favored the current meter.
These offsets describe the tested binaries. They are neither a Rust layout
guarantee nor an estimate of the frequency in an application.

## Method

Run `python tools/verification/measure.py` and repeat with `--placement`
in a full clone. The [harness](../../tools/verification/README.md)
compares the meter from c93cac5 with the current meter, compiled with
the same portable math and default target features at rustc -O.
Windows MSVC and Linux GNU under WSL2 ran sequentially on the same x86-64
machine. Rust 1.90.0 and 1.99.1 were matched across systems. Host CPU
busy percentages cover the second before each run and the entire process,
including one busy thread out of twelve. They come from Windows processor
time counters, including for the Linux guest.

Each cell contains minimum / median / median absolute deviation of nine
alternating pairs after warm-up. Ratios are current divided by previous
within each pair. A value below one favors current. Every batch feeds
131,072 frames at 48 kHz. Prior and current gate counts and LUFS bits
must agree. Independent [sum tests](../../crates/audio/loudness/src/lib.rs)
include nonfinite inputs. [Gate fixtures](../../crates/audio/loudness/tests/pins.rs)
cover absolute and relative threshold neighbors.

## Monitor cadence

Transit e55aa592, `crates/playback/src/monitor_path.rs`,
`MonitorStage::measure`, reads once per rendered block. We chose
128 and 512 frames. The readings include histogram scans and storing
the result. K weighting, transport and atomic publication are outside
the comparison. The first launch on each system is shown for all
channel counts. The second and third launches repeat the six-channel
comparison. The first Windows 1.90 launch is retained in full.

| System | Rust | Run | CPU before/during % | Channels | Push ratio | Read every 128 | Read every 512 |
| --- | --- | ---: | --- | ---: | --- | --- | --- |
| WSL2 | 1.90.0 | 1 | 3.4/12 | 1 | 0.946/1.000/0.000 | 0.987/0.997/0.003 | 0.986/0.997/0.007 |
| WSL2 | 1.90.0 | 1 | 3.4/12 | 2 | 0.578/0.604/0.000 | 0.964/0.980/0.005 | 0.896/0.929/0.008 |
| WSL2 | 1.90.0 | 1 | 3.4/12 | 4 | 0.491/0.505/0.001 | 0.860/0.959/0.005 | 0.857/0.870/0.008 |
| WSL2 | 1.90.0 | 1 | 3.4/12 | 6 | 0.558/0.569/0.001 | 0.945/0.950/0.005 | 0.832/0.841/0.003 |
| WSL2 | 1.90.0 | 1 | 3.4/12 | 8 | 0.489/0.515/0.008 | 0.914/0.925/0.006 | 0.738/0.800/0.003 |
| WSL2 | 1.90.0 | 2 | 1.8/10.8 | 6 | 0.558/0.569/0.010 | 0.944/0.952/0.004 | 0.839/0.848/0.008 |
| WSL2 | 1.90.0 | 3 | 3.7/14 | 6 | 0.556/0.568/0.000 | 0.887/0.947/0.004 | 0.830/0.851/0.003 |
| WSL2 | 1.99.1 | 1 | 4.2/12.4 | 1 | 0.952/1.000/0.000 | 0.994/0.997/0.002 | 0.881/1.009/0.014 |
| WSL2 | 1.99.1 | 1 | 4.2/12.4 | 2 | 0.716/0.753/0.000 | 0.929/0.989/0.004 | 0.928/0.960/0.017 |
| WSL2 | 1.99.1 | 1 | 4.2/12.4 | 4 | 0.514/0.550/0.000 | 0.959/0.963/0.002 | 0.869/0.873/0.004 |
| WSL2 | 1.99.1 | 1 | 4.2/12.4 | 6 | 0.820/0.835/0.002 | 0.937/0.984/0.005 | 0.869/0.937/0.002 |
| WSL2 | 1.99.1 | 1 | 4.2/12.4 | 8 | 0.471/0.498/0.006 | 0.904/0.924/0.004 | 0.641/0.780/0.005 |
| WSL2 | 1.99.1 | 2 | 5.1/10.7 | 6 | 0.800/0.834/0.000 | 0.967/0.981/0.006 | 0.922/0.936/0.009 |
| WSL2 | 1.99.1 | 3 | 4.2/9.7 | 6 | 0.821/0.835/0.008 | 0.921/0.985/0.002 | 0.933/0.943/0.006 |
| Windows | 1.90.0 | 1 | 5.4/10.3 | 1 | 0.967/1.000/0.001 | 0.986/1.000/0.006 | 0.988/0.997/0.003 |
| Windows | 1.90.0 | 1 | 5.4/10.3 | 2 | 0.596/0.610/0.000 | 0.970/0.977/0.001 | 0.922/0.927/0.004 |
| Windows | 1.90.0 | 1 | 5.4/10.3 | 4 | 0.486/0.500/0.000 | 0.874/0.957/0.003 | 0.860/0.862/0.002 |
| Windows | 1.90.0 | 1 | 5.4/10.3 | 6 | 2.422/2.442/0.011 | 1.161/1.171/0.003 | 1.487/1.499/0.003 |
| Windows | 1.90.0 | 1 | 5.4/10.3 | 8 | 0.455/0.470/0.003 | 0.910/0.918/0.001 | 0.771/0.779/0.005 |
| Windows | 1.90.0 | 2 | 2.9/11.6 | 6 | 0.563/0.568/0.000 | 0.939/0.949/0.001 | 0.823/0.847/0.003 |
| Windows | 1.90.0 | 3 | 2.8/9.2 | 6 | 0.527/0.568/0.001 | 0.943/0.950/0.002 | 0.842/0.846/0.002 |
| Windows | 1.99.1 | 1 | 7.2/10.7 | 1 | 0.949/0.999/0.001 | 0.995/1.001/0.001 | 0.984/0.995/0.002 |
| Windows | 1.99.1 | 1 | 7.2/10.7 | 2 | 0.726/0.726/0.000 | 0.982/0.986/0.002 | 0.886/0.953/0.002 |
| Windows | 1.99.1 | 1 | 7.2/10.7 | 4 | 0.507/0.508/0.000 | 0.933/0.961/0.001 | 0.862/0.867/0.002 |
| Windows | 1.99.1 | 1 | 7.2/10.7 | 6 | 0.813/0.821/0.001 | 0.897/0.980/0.003 | 0.858/0.940/0.002 |
| Windows | 1.99.1 | 1 | 7.2/10.7 | 8 | 0.492/0.506/0.003 | 0.927/0.930/0.002 | 0.788/0.793/0.002 |
| Windows | 1.99.1 | 2 | 1.4/9.7 | 6 | 0.812/0.821/0.001 | 0.909/0.979/0.001 | 0.923/0.941/0.006 |
| Windows | 1.99.1 | 3 | 2.7/11.4 | 6 | 0.811/0.820/0.001 | 0.965/0.979/0.001 | 0.927/0.938/0.003 |

## Controlled placement

The initial Windows 1.90 slowdown survived both read cadences but
disappeared after restarting. We did not record the initial addresses,
so the original outlier and the earlier hosted Linux report remain
unattributed. We then paired both meters at each offset modulo 4096,
using a padded array with a checked stride and sorting references by
address. The following rows show every regression and the immediately
adjacent controls. Times are ns/frame for accumulation without reads.

| System | Rust | CPU before/during % | Offset | Previous | Current | Ratio |
| --- | --- | --- | ---: | --- | --- | --- |
| WSL2 | 1.90.0 | 0.5/12 | 3888 | 2.632/2.647/0.014 | 1.495/1.503/0.002 | 0.550/0.568/0.002 |
| WSL2 | 1.90.0 | 0.5/12 | 3896 | 2.618/2.631/0.013 | 6.406/6.451/0.035 | 2.378/2.446/0.019 |
| WSL2 | 1.90.0 | 0.5/12 | 3904 | 2.617/2.618/0.001 | 1.488/1.489/0.001 | 0.558/0.568/0.001 |
| WSL2 | 1.90.0 | 0.5/12 | 3912 | 2.618/2.619/0.001 | 6.085/6.135/0.017 | 2.282/2.335/0.010 |
| WSL2 | 1.90.0 | 0.5/12 | 3920 | 2.617/2.618/0.001 | 1.487/1.488/0.001 | 0.553/0.568/0.006 |
| WSL2 | 1.90.0 | 0.5/12 | 3928 | 2.618/2.619/0.001 | 6.260/6.306/0.042 | 2.322/2.409/0.018 |
| WSL2 | 1.90.0 | 0.5/12 | 3936 | 2.616/2.619/0.002 | 1.486/1.486/0.001 | 0.548/0.568/0.010 |
| WSL2 | 1.99.1 | 3.1/12.2 | 3888 | 2.636/2.638/0.002 | 2.165/2.168/0.003 | 0.763/0.821/0.005 |
| WSL2 | 1.99.1 | 3.1/12.2 | 3896 | 2.622/2.625/0.003 | 7.078/7.116/0.019 | 2.564/2.711/0.027 |
| WSL2 | 1.99.1 | 3.1/12.2 | 3904 | 2.620/2.624/0.004 | 2.155/2.158/0.001 | 0.801/0.822/0.010 |
| WSL2 | 1.99.1 | 3.1/12.2 | 3912 | 2.623/2.624/0.001 | 6.835/6.879/0.044 | 2.243/2.619/0.014 |
| WSL2 | 1.99.1 | 3.1/12.2 | 3920 | 2.622/2.624/0.001 | 2.158/2.159/0.001 | 0.809/0.823/0.005 |
| WSL2 | 1.99.1 | 3.1/12.2 | 3928 | 2.622/2.666/0.010 | 6.136/6.170/0.031 | 2.200/2.325/0.023 |
| WSL2 | 1.99.1 | 3.1/12.2 | 3936 | 2.622/2.624/0.001 | 2.155/2.156/0.001 | 0.800/0.822/0.015 |
| Windows | 1.90.0 | 3.4/12.6 | 3888 | 2.637/2.651/0.011 | 1.495/1.504/0.001 | 0.376/0.567/0.001 |
| Windows | 1.90.0 | 3.4/12.6 | 3896 | 2.621/2.657/0.034 | 6.403/6.435/0.030 | 2.375/2.441/0.020 |
| Windows | 1.90.0 | 3.4/12.6 | 3904 | 2.621/2.623/0.001 | 1.487/1.487/0.000 | 0.556/0.567/0.000 |
| Windows | 1.90.0 | 3.4/12.6 | 3912 | 2.623/2.625/0.002 | 6.081/6.100/0.016 | 2.294/2.324/0.009 |
| Windows | 1.90.0 | 3.4/12.6 | 3920 | 2.622/2.623/0.000 | 1.486/1.488/0.001 | 0.561/0.567/0.000 |
| Windows | 1.90.0 | 3.4/12.6 | 3928 | 2.622/2.624/0.001 | 6.260/6.262/0.002 | 2.361/2.387/0.006 |
| Windows | 1.90.0 | 3.4/12.6 | 3936 | 2.623/2.625/0.002 | 1.487/1.488/0.001 | 0.561/0.567/0.000 |
| Windows | 1.99.1 | 2.6/11.3 | 3888 | 2.634/2.649/0.014 | 2.166/2.167/0.001 | 0.650/0.822/0.008 |
| Windows | 1.99.1 | 2.6/11.3 | 3896 | 2.619/2.621/0.002 | 7.078/7.106/0.027 | 2.672/2.709/0.006 |
| Windows | 1.99.1 | 2.6/11.3 | 3904 | 2.620/2.621/0.001 | 2.157/2.158/0.002 | 0.813/0.824/0.001 |
| Windows | 1.99.1 | 2.6/11.3 | 3912 | 2.620/2.621/0.002 | 6.834/6.840/0.005 | 2.479/2.608/0.011 |
| Windows | 1.99.1 | 2.6/11.3 | 3920 | 2.619/2.621/0.001 | 2.158/2.159/0.001 | 0.815/0.824/0.001 |
| Windows | 1.99.1 | 2.6/11.3 | 3928 | 2.621/2.621/0.000 | 6.136/6.165/0.027 | 2.327/2.352/0.011 |
| Windows | 1.99.1 | 2.6/11.3 | 3936 | 2.621/2.621/0.000 | 2.153/2.155/0.001 | 0.813/0.822/0.000 |

## Execution and decision

On a Ryzen 9 5900X, GDB stopped and single-stepped through all three
packed double additions in the six-channel loop of the cadence binaries
(29c4f2e) on both compilers and systems. Locate `currentKj6_` in the
emitted assembly, match its three `addpd` instructions to the linked
disassembly and break on each before running the harness. Confirm that
each instruction advances to its successor. Debugger runs are untimed.

In the placement builds the three 16-byte stores start at meter offsets
28,832, 28,848 and 28,864. A meter starting at page offset 3,928, 3,912
or 3,896 respectively places one store at byte 4,088 modulo 4,096.
Eight bytes fall on either side of the page boundary. This predicts all
three slow offsets on each build. The diagnostic counts in the runner
also include scalar additions from the final reduction.

Keep the existing production code. There is no remaining scalar pair
to replace on these builds. Reopen production work if a consumer shows
a material penalty. Check placement in the consumer binary first.
Changing the public type's alignment would affect enclosing layouts
and needs a separate decision. ARM64 correctness checks do not establish
the same timing behavior on ARM hardware.

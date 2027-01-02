#[path = "adapter/signal.rs"]
mod signal;

use transit_audio_file_flac::*;

const BLOCK: usize = 1024;
const TOTAL: usize = 96 * BLOCK;
const LIMITS: Limits = Limits { metadata_bytes: 65536, metadata_blocks: 64, frame_bytes: 32768, work: 262144 };
const BUDGET: Budget = Budget { requests: 4096, bytes: 128 << 20, work: 1 << 31, candidates: 4096 };

fn inspect(file: &[u8], revision: u64) -> (Source, Option<Table<'_>>) {
    let extent = file.len() as u64;
    let mut scan = Inspection::new(extent, LIMITS);
    let mut input = file;
    loop {
        match scan.step(input).unwrap() {
            Inspect::Read { offset, len } => input = &file[offset as usize..][..len],
            Inspect::Done { info, audio } => {
                validate_metadata(&file[..audio as usize], LIMITS).unwrap();
                assert_eq!((info.rate(), info.channels(), info.bits()), (48000, 2, 16));
                let table = scan.table().map(|span| Table { payload: &file[span.offset as usize..][..span.len as usize], span });
                let source = Source { info, audio, extent, revision, limits: LIMITS };
                return (source, table);
            }
        }
    }
}

fn sequential(file: &[u8], src: Source, total: usize) -> [Vec<i32>; 2] {
    let mut reader = Decoder::new(src.info, src.audio, src.extent, src.limits);
    let mut pcm = [vec![0; total], vec![0; total]];
    let mut scratch = vec![0; 8192];
    let [left, right] = &mut pcm;
    let mut start = 0;
    while reader.offset() < src.extent {
        let frame = reader.decode(&file[reader.offset() as usize..], &mut scratch, &mut [&mut left[start..], &mut right[start..]]).unwrap();
        assert!(frame.samples > 0);
        start += frame.samples;
    }
    reader.finish().unwrap();
    assert_eq!(start, total);
    for (channel, plane) in pcm.iter().enumerate() {
        for (i, &value) in plane.iter().enumerate() {
            assert_eq!(value, signal::sample(channel, i), "channel {channel}, sample {i}");
        }
    }
    pcm
}

fn checked<'a>(file: &[u8], revision: u64, stride: u64, total: usize, points: &'a mut [Point]) -> Result<Report<'a>, Fault> {
    let (src, table) = inspect(file, revision);
    let mem = Workspace { scratch: &mut vec![0; 8192], decoded: &mut vec![0; 8192], packed: &mut [0; 4] };
    let mut op = verify(src, table, points, stride, mem, BUDGET)?;
    let mut input = None;
    loop {
        match op.step(revision, input)? {
            Step::Read { offset, len } => input = Some(&file[offset as usize..][..len]),
            Step::Done(report) => {
                assert_eq!(report.samples, total as u64);
                return Ok(report);
            }
        }
    }
}

struct Playback<'a> {
    file: &'a [u8],
    pcm: &'a [Vec<i32>; 2],
    src: Source,
    index: Option<Index<'a>>,
    strict: bool,
    label: &'a str,
}

#[derive(Clone, Copy)]
enum Failure {
    Changed,
    Short(u64),
    PastEnd,
    Unanchored,
}

impl Playback<'_> {
    fn read(&self, cursor: &mut Cursor<'_>, pattern: &str, target: Option<usize>, n: usize) -> u64 {
        self.request(cursor, pattern, target, n, None)
    }

    fn request(&self, cursor: &mut Cursor<'_>, pattern: &str, target: Option<usize>, n: usize, failure: Option<Failure>) -> u64 {
        let before = cursor.position();
        let first = target.unwrap_or(before as usize);
        let mut output = [vec![i32::MAX; n], vec![i32::MAX; n]];
        let [left, right] = &mut output;
        let mut planes = [&mut left[..], &mut right[..]];
        let mut staging = vec![0; n * 2];
        let capacity = 2 * usize::from(self.src.info.max_block());
        let mem = Workspace { scratch: &mut vec![0; capacity], decoded: &mut vec![0; capacity], packed: &mut [] };
        let pos = target.map(|p| p as u64);
        let mut calls = 0;
        let mut bytes = 0;
        let result = (|| -> Result<_, Fault> {
            let mut op = if self.strict {
                cursor.read_anchored(pos, self.index, &mut planes, &mut staging, mem, BUDGET)
            } else {
                cursor.read(pos, self.index, &mut planes, &mut staging, mem, BUDGET)
            }?;
            let mut input = None;
            let mut revision = self.src.revision;
            loop {
                match op.step(revision, input)? {
                    Step::Read { offset, len } => {
                        calls += 1;
                        bytes += len as u64;
                        if matches!(failure, Some(Failure::Changed)) {
                            revision += 1;
                        }
                        let short = matches!(failure, Some(Failure::Short(k)) if calls == k);
                        input = Some(&self.file[offset as usize..][..len - usize::from(short)]);
                    }
                    Step::Done(landing) => return Ok((landing, op.cost())),
                }
            }
        })();
        if let Some(expected) = failure {
            let Err(fault) = result else { panic!("unexpected success: {pattern}") };
            let rule = match expected {
                Failure::Changed => "S.Changed",
                Failure::Short(k) => {
                    assert_eq!(calls, k);
                    "I.Read"
                }
                Failure::PastEnd => {
                    // A verified index can also establish an undeclared end.
                    if self.src.info.total().is_some() {
                        assert_eq!(calls, 0);
                    }
                    "B.Unresolved"
                }
                Failure::Unanchored => "S.Unanchored",
            };
            assert_eq!(fault.rule, rule, "{pattern}");
            assert_eq!(cursor.position(), before);
            assert!(output.iter().flatten().all(|&x| x == i32::MAX));
            return calls;
        }
        let (landing, cost) = result.unwrap();
        assert_eq!((cost.requests, cost.bytes), (calls, bytes));
        assert_eq!((landing.first, landing.samples), (first as u64, n));
        assert_eq!(cursor.position(), (first + n) as u64);
        if self.strict {
            assert_eq!(landing.evidence, Evidence::Anchored);
        }
        if pattern == "cold" {
            if self.strict {
                assert!(calls <= 2);
                assert_eq!(cost.frames, 1);
            } else if self.index.is_none_or(|i| i.points().len() == 1) {
                let expected = (first / BLOCK + 2).min(96);
                assert_eq!(calls, expected as u64);
            }
        }
        if matches!(pattern, "jump" | "local_suffix") {
            assert_eq!(landing.evidence, Evidence::FrameChecked);
            if pattern == "jump" {
                assert_eq!(landing.route, Route::Table);
            }
        }
        for (plane, reference) in output.iter().zip(self.pcm) {
            assert_eq!(plane, &reference[first..first + n]);
        }
        println!(
            "read {} strict={} pattern={pattern} first={first} n={n} requests={} bytes={} work={} frames={} route={:?} evidence={:?}",
            self.label, self.strict, cost.requests, cost.bytes, cost.work, cost.frames, landing.route, landing.evidence
        );
        calls
    }

    fn exercise(&self, prepared: Option<Index<'_>>) {
        let mut suffix = vec![0; BLOCK * 2];
        for block in [1, 8, 23, 24, 47, 72, 95] {
            let mut cold = Cursor::new(self.src, &mut suffix).unwrap();
            self.read(&mut cold, "cold", Some(block * BLOCK + 13), 32);
        }
        let mut cursor = Cursor::new(self.src, &mut suffix).unwrap();
        self.read(&mut cursor, "first", None, 13);
        self.read(&mut cursor, "suffix", None, 51);
        self.request(&mut cursor, "changed", None, BLOCK, Some(Failure::Changed));
        self.request(&mut cursor, "short", None, BLOCK, Some(Failure::Short(1)));
        let far = Some(83 * BLOCK + 73);
        let mut other_suffix = vec![0; BLOCK * 2];
        let mut other = Cursor::new(self.src, &mut other_suffix).unwrap();
        self.read(&mut other, "prime", None, 64);
        let last = self.read(&mut other, "multi", far, 3 * BLOCK);
        assert!(last >= 4);
        self.request(&mut cursor, "late", far, 3 * BLOCK, Some(Failure::Short(last)));

        self.read(&mut cursor, "cross", None, BLOCK);
        self.read(&mut cursor, "far", Some(85 * BLOCK + 111), 65);
        self.read(&mut cursor, "resume_far", None, 128);
        self.read(&mut cursor, "back", Some(3 * BLOCK + 991), 16);
        self.read(&mut cursor, "resume_back", None, 512);
        self.read(&mut cursor, "last_block", Some(TOTAL - BLOCK), BLOCK);
        self.read(&mut cursor, "last_sample", Some(TOTAL - 1), 1);
        self.read(&mut cursor, "retry", far, 3 * BLOCK);
        for start in [TOTAL + 1, TOTAL - 1] {
            self.request(&mut cursor, "past", Some(start), 2, Some(Failure::PastEnd));
        }
        self.read(&mut cursor, "after_past", None, 16);
        self.read(&mut cursor, "same_block_back", Some(86 * BLOCK + 11), 8);
        if !self.strict && self.index.is_some_and(|idx| idx.points().len() == 4) {
            let mut local = Cursor::new(self.src, &mut other_suffix).unwrap();
            self.read(&mut local, "jump", Some(72 * BLOCK + 17), 32);
            let strict = Playback { strict: true, index: prepared, ..*self };
            strict.request(&mut local, "upgrade", None, 16, Some(Failure::Unanchored));
            self.read(&mut local, "local_suffix", None, 16);
        }
    }
}

#[derive(Default)]
struct Sink {
    file: Vec<u8>,
    patches: Vec<(usize, usize)>,
    reject: Option<usize>,
}

impl Sink {
    fn drive<T>(&mut self, mut op: Operation<'_, '_, T>) -> Result<T, Fault> {
        let mut reply = None;
        loop {
            match op.step(reply)? {
                WriteStep::Write { offset, bytes } => {
                    let start = offset as usize;
                    assert!(start <= self.file.len());
                    let end = start + bytes.len();
                    if start < self.file.len() {
                        assert!(end <= self.file.len());
                        self.patches.push((start, bytes.len()));
                        if self.reject == Some(self.patches.len()) {
                            return match op.step(Some(false)) {
                                Err(fault) => Err(fault),
                                Ok(_) => panic!("writer accepted rejected patch"),
                            };
                        }
                    } else {
                        self.file.resize(end, 0);
                    }
                    self.file[start..end].copy_from_slice(bytes);
                    reply = Some(true);
                }
                WriteStep::Done(value) => return Ok(value),
            }
        }
    }
}

fn encode(pcm: &[Vec<i32>; 2], reject: Option<usize>) -> Sink {
    let format = Format { rate: 48000, channels: 2, bits: 16, effort: Effort::Fast, mask: None };
    let limits = WriteLimits { samples: TOTAL as u64, extent: 1 << 22, requests: 4096, bytes: 1 << 23, work: 1 << 34, metadata: 65536 };
    let need = requirements(format).unwrap();
    let space = WriteSpace {
        pending: &mut vec![0; need.pending],
        encoded: &mut vec![0; need.encoded],
        scratch: &mut vec![0; need.scratch],
        points: &mut [Point::default(); 4],
    };
    let mut writer = Writer::new(format, limits, space).unwrap();
    let mut sink = Sink { reject, ..Sink::default() };
    sink.drive(writer.open(None, &[]).unwrap()).unwrap();
    sink.drive(writer.append(&[&pcm[0], &pcm[1]]).unwrap()).unwrap();
    let result = sink.drive(writer.finish().unwrap());
    if reject.is_some() {
        let Err(fault) = result else { panic!("unexpected completion") };
        assert_eq!(fault.rule, "I.Write");
        assert!(writer.poisoned());
        let Err(reuse) = writer.finish() else { panic!("poisoned writer reopened") };
        assert_eq!(reuse.rule, "I.Write");
    } else {
        let summary = result.unwrap();
        assert_eq!(summary.end, sink.file.len() as u64);
        assert_eq!(summary.samples, pcm[0].len() as u64);
        assert_eq!(summary.digest, sink.file[26..42]);
    }
    sink
}

#[test]
fn backpatches() {
    let pcm = std::array::from_fn(|c| (0..TOTAL).map(|i| signal::sample(c, i)).collect());
    let good = encode(&pcm, None);
    let mut points = [Point::default(); 96];
    let report = checked(&good.file, 1000, 1, TOTAL, &mut points).unwrap();
    assert_eq!(report.digest, DigestStatus::Verified);
    sequential(&good.file, inspect(&good.file, 1000).0, TOTAL);
    assert_eq!(good.patches, [(46, 18), (64, 18), (12, 6), (26, 16), (21, 5)]);
    for n in 1..=good.patches.len() {
        let failed = encode(&pcm, Some(n));
        assert_eq!(failed.patches, good.patches[..n]);
        let (offset, len) = good.patches[n - 1];
        // Even a verified digest cannot stand in for a successful finish.
        if offset == 21 {
            assert_eq!(prefix42(&failed.file).unwrap().total(), None);
            let leftover = checked(&failed.file, 1001, 1, TOTAL, &mut points).unwrap();
            assert_eq!(leftover.digest, DigestStatus::Verified);
        }
        println!("patch n={n} offset={offset} bytes={len} rejected=true poisoned=true");
    }
}

#[test]
fn playback() {
    let mut revision = 0;
    for lpc in [false, true] {
        for slots in [0, 1, 4] {
            for unknown in [false, true] {
                revision += 2;
                let mut file = signal::stream(lpc, slots, unknown);
                let (src, table) = inspect(&file, revision);
                assert_eq!(src.info.total(), (!unknown).then_some(TOTAL as u64));
                let pcm = sequential(&file, src, TOTAL);
                let mut loaded = [Point::default(); 4];
                let ordinary = table.map(|t| load_table(src, t, &mut loaded).unwrap());
                assert_eq!(ordinary.map_or(0, |idx| idx.points().len()), slots);

                let mut points = [Point::default(); 96];
                let report = checked(&file, revision, 1, TOTAL, &mut points).unwrap();
                assert_eq!(report.digest, DigestStatus::Absent);
                assert_eq!(report.frames, 96);
                assert!(report.index.anchored());
                assert_eq!(report.index.points().len(), 96);
                let mut sparse = [Point::default(); 16];
                let sparse = checked(&file, revision, 6, TOTAL, &mut sparse).unwrap();
                let retained: Vec<_> = sparse.index.points().iter().map(|p| p.sample).collect();
                assert_eq!(retained, (0..TOTAL as u64).step_by(6 * BLOCK).collect::<Vec<_>>());
                let label = format!("lpc={lpc} slots={slots} unknown={unknown}");
                for (strict, index) in [(false, ordinary), (true, Some(report.index))] {
                    Playback { file: &file, pcm: &pcm, src, index, strict, label: &label }.exercise(Some(report.index));
                }

                file[26..42].fill(0xa5);
                let Err(fault) = checked(&file, revision + 1, 1, TOTAL, &mut points) else {
                    panic!("accepted incorrect digest");
                };
                assert_eq!(fault.rule, "D.Mismatch");
            }
        }
    }
}

#[test]
fn short_tail() {
    let total = TOTAL - 137;
    let original = std::array::from_fn(|c| (0..total).map(|i| signal::sample(c, i)).collect());
    let sink = encode(&original, None);
    let (src, table) = inspect(&sink.file, 1002);
    assert_eq!(src.info.total(), Some(total as u64));
    let pcm = sequential(&sink.file, src, total);
    let mut loaded = [Point::default(); 4];
    let ordinary = load_table(src, table.unwrap(), &mut loaded).unwrap();
    let mut points = [Point::default(); 24];
    let report = checked(&sink.file, 1002, 1, total, &mut points).unwrap();
    assert_eq!(report.digest, DigestStatus::Verified);
    for (strict, index) in [(false, ordinary), (true, report.index)] {
        let view = Playback { file: &sink.file, pcm: &pcm, src, index: Some(index), strict, label: "short_tail=true" };
        let mut suffix = vec![0; 8192];
        let mut cursor = Cursor::new(src, &mut suffix).unwrap();
        view.read(&mut cursor, "last_short", Some(total - 1), 1);
        view.read(&mut cursor, "end", None, 0);
        view.request(&mut cursor, "past_short", None, 1, Some(Failure::PastEnd));
    }
}

//! Synthetic recovery oracle. Only completed submissions enter the reference planes.
use std::mem::ManuallyDrop;
use transit_audio_file_flac::*;

const CAP: u64 = 8192;
const WORK: u64 = 1_000_000_000;

const STEREO: Format = Format { rate: 48_000, channels: 2, bits: 16, effort: Effort::Fast, mask: None };
const LIMITS: WriteLimits = WriteLimits { samples: CAP, extent: 100_000, requests: 256, bytes: 200_000, work: WORK, metadata: 4096 };

fn session<T>(work: u64, run: impl FnOnce(&mut Writer<'_>) -> T) -> T {
    configured(STEREO, WriteLimits { work, ..LIMITS }, run)
}

fn configured<T>(format: Format, limits: WriteLimits, run: impl FnOnce(&mut Writer<'_>) -> T) -> T {
    let need = requirements(format).unwrap();
    let mut pending = vec![0; need.pending];
    let mut encoded = vec![0; need.encoded];
    let mut scratch = vec![0; need.scratch];
    let mut points = [Point::default()];
    let space = WriteSpace { pending: &mut pending, encoded: &mut encoded, scratch: &mut scratch, points: &mut points };
    run(&mut Writer::new(format, limits, space).unwrap())
}

#[derive(Clone, Copy, Debug)]
enum Exit {
    Complete,
    EarlyReply,
    DropBefore,
    ForgetBefore,
    DropWrite,
    ForgetWrite,
    Negative,
    Missing,
}
use Exit::*;

fn drive<T>(mut op: Operation<'_, '_, T>, sink: &mut Vec<u8>, exit: Exit) -> Option<T> {
    match exit {
        EarlyReply => {
            assert_eq!(op.step(Some(true)).err().unwrap().rule, "W.State");
            return None;
        }
        DropBefore => return None,
        ForgetBefore => {
            let _forgotten = ManuallyDrop::new(op);
            return None;
        }
        _ => {}
    }
    let mut reply = None;
    loop {
        match op.step(reply).unwrap() {
            WriteStep::Done(value) => {
                assert!(matches!(exit, Complete));
                assert_eq!(op.step(None).err().unwrap().rule, "W.State");
                return Some(value);
            }
            WriteStep::Write { offset, bytes } => match exit {
                DropWrite => return None,
                ForgetWrite => {
                    let _forgotten = ManuallyDrop::new(op);
                    return None;
                }
                Negative | Missing => {
                    let reply = matches!(exit, Negative).then_some(false);
                    assert_eq!(op.step(reply).err().unwrap().rule, "I.Write");
                    return None;
                }
                _ => {
                    let start = usize::try_from(offset).unwrap();
                    assert!(start <= sink.len());
                    let end = start + bytes.len();
                    sink.resize(end.max(sink.len()), 0);
                    sink[start..end].copy_from_slice(bytes);
                    reply = Some(true);
                }
            },
        }
    }
}

fn reference(left: &[i32], right: &[i32]) -> Vec<u8> {
    encode(STEREO, LIMITS, &[left, right])
}

fn encode(format: Format, limits: WriteLimits, planes: &[&[i32]]) -> Vec<u8> {
    configured(format, limits, |w| {
        let mut bytes = Vec::new();
        drive(w.open(None, &[]).unwrap(), &mut bytes, Complete).unwrap();
        drive(w.append(planes).unwrap(), &mut bytes, Complete).unwrap();
        drive(w.finish().unwrap(), &mut bytes, Complete).unwrap();
        bytes
    })
}

#[derive(Clone, Copy, Debug)]
enum Input {
    Audio(usize),
    Empty,
    BadCount,
    Ragged,
    OutOfRange,
}
use Input::*;

#[derive(Clone, Copy, Debug)]
enum Call {
    Open,
    Append(Input),
    Retry(Input, bool), // whether to supply the accepted offset
    Finish,
    Salvage,
}
use Call::*;

#[derive(Default)]
struct Model {
    open: bool,
    finished: bool,
    poisoned: bool,
    hold: Option<&'static str>,
    // Capture all diagnostic fields to check exact replays of the predicted cause.
    first: Option<(Fault, Option<WriteLimit>)>,
    left: Vec<i32>,
    right: Vec<i32>,
    sink: Vec<u8>,
    serial: i32,
}

impl Model {
    fn refusal(&self, call: Call) -> Option<&'static str> {
        if self.poisoned {
            return Some("I.Write");
        }
        if self.finished || !self.open {
            return (self.finished || !matches!(call, Open)).then_some("W.State");
        }
        match call {
            Open => Some("W.State"),
            Append(_) | Finish if self.hold.is_some() => self.hold,
            Retry(_, false) | Retry(Empty, _) => Some("W.State"),
            Retry(_, _) if self.hold.is_none() => Some("W.State"),
            Append(input) | Retry(input, _) => match input {
                BadCount | Ragged | OutOfRange => Some("W.Range"),
                Audio(n) if (self.left.len() + n) as u64 > CAP => Some("W.Fit"),
                _ => None,
            },
            Finish | Salvage if self.left.is_empty() => Some("W.Empty"),
            _ => None,
        }
    }

    fn check(&mut self, w: &mut Writer<'_>, call: Call, exit: Exit) {
        self.serial += 1;
        let offset = self.left.len() as u64;
        let cost = w.cost();
        let expected = self.refusal(call);
        let input = match call {
            Append(i) | Retry(i, _) => i,
            _ => Empty,
        };
        let n = match input {
            Audio(n) => n,
            Empty | BadCount => 0,
            _ => 1,
        };
        let left = vec![self.serial; n];
        let right = vec![-self.serial; n];
        let planes: &[&[i32]] = match input {
            BadCount => &[&[]],
            Ragged => &[&[], &right],
            OutOfRange => &[&left, &[32768]],
            _ => &[&left, &right],
        };
        // Keep start errors separate from step failures. A blocked operation
        // must be refused before the caller can step it.
        let sink = &mut self.sink;
        let result = match call {
            Open => w.open(None, &[]).map(|op| drive(op, sink, exit).map(|_| None)),
            Append(_) => w.append(planes).map(|op| drive(op, sink, exit).map(|_| None)),
            Retry(_, correct) => w
                .retry_append(
                    if correct {
                        offset
                    } else if offset > 0 && self.serial % 2 == 0 {
                        offset - 1
                    } else {
                        offset + 1
                    },
                    planes,
                )
                .map(|op| drive(op, sink, exit).map(|_| None)),
            Finish => w.finish().map(|op| drive(op, sink, exit).map(Some)),
            Salvage => w.finish_prefix().map(|op| drive(op, sink, exit).map(|p| Some(p.summary))),
        };
        assert_eq!(result.as_ref().err().map(|e| e.rule), expected, "{call:?} {exit:?}");
        match result {
            Err(fault) if self.open && !self.poisoned && !self.finished => {
                let diagnostic = (fault, w.refusal());
                if self.hold.is_some() && matches!(call, Append(_) | Finish) {
                    assert_eq!(cost, w.cost());
                    assert_eq!(*self.first.get_or_insert(diagnostic), diagnostic);
                } else if !matches!(input, Empty) && self.hold.is_none() {
                    self.hold = expected;
                    self.first = Some(diagnostic);
                }
                if expected == Some("W.Fit") {
                    assert_eq!(w.refusal(), Some(WriteLimit::Samples));
                }
            }
            Err(_) => {}
            Ok(None) => match exit {
                DropWrite | ForgetWrite | Negative | Missing => self.poisoned = true,
                _ if !matches!(input, Empty) => {
                    self.hold.get_or_insert("W.Unfinished");
                }
                _ => {}
            },
            Ok(Some(None)) => {
                self.open = true;
                if n > 0 {
                    self.hold = None;
                    self.first = None;
                    self.left.extend(left);
                    self.right.extend(right);
                }
            }
            Ok(Some(Some(summary))) => {
                self.finished = true;
                assert_eq!(summary.samples, offset);
                assert_eq!(summary.end, self.sink.len() as u64);
                assert_eq!(self.sink, reference(&self.left, &self.right));
            }
        }
        assert_eq!(w.poisoned(), self.poisoned, "{call:?} {exit:?}");
        if !self.poisoned {
            assert_eq!(w.samples(), self.left.len() as u64);
        }
    }
}

#[test]
fn generated_recovery_traces() {
    let inputs = [Empty, BadCount, Ragged, OutOfRange, Audio(3), Audio(8193)];
    for seed in 1..=48_u32 {
        session(WORK, |w| {
            let mut m = Model::default();
            let mut state = seed;
            let mut draw = |count: usize| {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                state as usize % count
            };
            m.check(w, Append(Audio(1)), Complete);
            m.check(w, Open, Complete);
            m.check(w, Finish, Complete);
            m.check(w, Salvage, Complete);
            for _ in 0..20 {
                let input = inputs[draw(inputs.len())];
                let call = match draw(9) {
                    0 => Open,
                    1 => Retry(input, false),
                    2 | 3 => Retry(input, true),
                    4 | 5 => Retry(Audio(1 + draw(8)), true),
                    6 if m.hold.is_some() => Finish,
                    _ => Append(input),
                };
                let exit = [DropBefore, ForgetBefore, EarlyReply, Complete, Complete][draw(5)];
                m.check(w, call, exit);
            }

            // Ensure every trace ends with a nonempty accepted prefix.
            if m.hold.is_some() {
                m.check(w, Retry(Audio(2), true), Complete);
            }
            m.check(w, Append(Audio(7)), Complete);
            m.check(w, Finish, DropBefore);
            match seed % 4 {
                0 => m.check(w, Finish, Complete),
                1 => {
                    m.check(w, Append(Audio(8193)), Complete);
                    m.check(w, Retry(Audio(3), true), ForgetBefore);
                    m.check(w, Retry(OutOfRange, true), Complete);
                    m.check(w, Finish, Complete);
                    m.check(w, Salvage, Complete);
                }
                2 => {
                    m.check(w, Append(Audio(4096)), ForgetBefore);
                    m.check(w, Finish, Complete);
                    m.check(w, Retry(Audio(4096), true), Complete);
                    m.check(w, Append(Audio(3)), Complete);
                    m.check(w, Finish, Complete);
                }
                _ => {
                    let exit = [Negative, Missing, DropWrite, ForgetWrite][(seed / 4 % 4) as usize];
                    match seed / 16 {
                        0 => m.check(w, Append(Audio(4096)), exit),
                        1 => {
                            m.check(w, Append(BadCount), Complete);
                            m.check(w, Retry(Audio(4096), true), exit);
                        }
                        _ => {
                            m.check(w, Append(OutOfRange), Complete);
                            m.check(w, Salvage, exit);
                        }
                    }
                }
            }
            for call in [Open, Append(Empty), Retry(Audio(1), true), Finish, Salvage] {
                m.check(w, call, Complete);
            }
        });
    }
}

fn with_limit(limit: WriteLimit, value: u64) -> WriteLimits {
    match limit {
        WriteLimit::Samples => WriteLimits { samples: value, ..LIMITS },
        WriteLimit::Extent => WriteLimits { extent: value, ..LIMITS },
        WriteLimit::Requests => WriteLimits { requests: value, ..LIMITS },
        WriteLimit::Bytes => WriteLimits { bytes: value, ..LIMITS },
        WriteLimit::Work => WriteLimits { work: value, ..LIMITS },
        WriteLimit::Metadata => WriteLimits { metadata: value, ..LIMITS },
        WriteLimit::Comment => panic!("fixed by the format"),
    }
}

// Use the admission boundary for an accepted tail, without assuming the
// implementation's accounting formula for reserved patching or encoding.
fn tail_budget(limit: WriteLimit) -> WriteLimits {
    let mut low = 0;
    let mut high = WORK;
    while low < high {
        let mid = (low + high) / 2;
        let admitted = configured(STEREO, with_limit(limit, mid), |w| {
            let Ok(op) = w.open(None, &[]) else {
                return false;
            };
            drive(op, &mut Vec::new(), Complete).unwrap();
            w.append(&[&[1], &[-1]]).is_ok()
        });
        if admitted {
            high = mid;
        } else {
            low = mid + 1;
        }
    }
    with_limit(limit, high)
}

#[test]
fn refused_empty_does_not_hold_the_reserved_tail() {
    configured(STEREO, tail_budget(WriteLimit::Work), |w| {
        let mut m = Model::default();
        m.check(w, Open, Complete);
        m.check(w, Append(Audio(1)), Complete);
        assert_eq!(w.append(&[&[], &[]]).err().unwrap().rule, "W.Fit");
        assert_eq!(w.refusal(), Some(WriteLimit::Work));
        assert_eq!(w.samples(), 1);
        m.check(w, Finish, Complete);
    });
}

#[test]
fn append_budgets_preserve_the_prefix() {
    use WriteLimit::*;
    let block = vec![19; 8191];
    let planes: &[&[i32]] = &[&block, &block];
    for limit in [Samples, Extent, Requests, Bytes, Work] {
        configured(STEREO, tail_budget(limit), |w| {
            let mut sink = Vec::new();
            drive(w.open(None, &[]).unwrap(), &mut sink, Complete).unwrap();
            drive(w.append(&[&[1], &[-1]]).unwrap(), &mut sink, Complete).unwrap();
            let first = w.append(planes).err().unwrap();
            assert_eq!(first.rule, "W.Fit", "{limit:?}");
            assert_eq!(w.refusal(), Some(limit));
            assert_eq!(w.samples(), 1);
            assert_eq!(w.retry_append(1, planes).err().unwrap().rule, "W.Fit");
            assert_eq!(w.refusal(), Some(limit));
            assert_eq!(w.samples(), 1);
            assert_eq!(w.retry_append(0, planes).err().unwrap().rule, "W.State");
            let cost = w.cost();
            assert_eq!(w.finish().err().unwrap(), first);
            assert_eq!(w.refusal(), Some(limit));
            assert_eq!(w.cost(), cost);
            let prefix = drive(w.finish_prefix().unwrap(), &mut sink, Complete).unwrap();
            assert_eq!(prefix.summary.samples, 1);
            assert_eq!(sink, reference(&[1], &[-1]));
        });
    }
}

#[test]
fn opening_refusals_are_not_audio_holds() {
    // Reuse one short value to exceed the 24-bit comment block length.
    let value = "x".repeat(4096);
    let oversized = vec![("TITLE", value.as_str()); 4096];
    type Case<'a> = (&'a [(&'a str, &'a str)], &'a str, Option<WriteLimit>);
    let cases: [Case<'_>; 4] = [
        (&[("=", "")], "W.Range", None),
        (&[("WAVEFORMATEXTENSIBLE_CHANNEL_MASK", "0x3")], "U.Mask", None),
        (&[("TITLE", &value)], "W.Fit", Some(WriteLimit::Metadata)),
        (&oversized, "W.Fit", Some(WriteLimit::Comment)),
    ];
    for (tags, rule, limit) in cases {
        let limits =
            if limit == Some(WriteLimit::Comment) { WriteLimits { metadata: 1 << 26, extent: 1 << 26, bytes: 1 << 26, ..LIMITS } } else { LIMITS };
        configured(STEREO, limits, |w| {
            assert_eq!(w.open(None, tags).err().unwrap().rule, rule);
            assert_eq!(w.refusal(), limit);
            assert!(!w.poisoned());
            assert_eq!(w.samples(), 0);
            let mut m = Model::default();
            m.check(w, Open, Complete);
            m.check(w, Append(Audio(3)), Complete);
            m.check(w, Finish, Complete);
        });
    }
}

#[test]
fn storage_and_format_refusals() {
    for format in [Format { bits: 8, ..STEREO }, Format { channels: 0, ..STEREO }, Format { channels: 9, ..STEREO }, Format { rate: 0, ..STEREO }] {
        assert_eq!(requirements(format).err().unwrap().rule, "W.Range");
    }
    let need = requirements(STEREO).unwrap();
    for short in 0..4 {
        let mut pending = vec![0; need.pending - usize::from(short == 0)];
        let mut encoded = vec![0; need.encoded - usize::from(short == 1)];
        let mut scratch = vec![0; need.scratch - usize::from(short == 2)];
        let mut points = vec![Point::default(); usize::from(short != 3)];
        let space = WriteSpace { pending: &mut pending, encoded: &mut encoded, scratch: &mut scratch, points: &mut points };
        assert_eq!(Writer::new(STEREO, LIMITS, space).err().unwrap().rule, "B.Storage");
    }
}

fn retry_trace(format: Format, n: usize) {
    // Three frames are already accepted. Count positions in frames even
    // for non-byte-aligned widths and when several encoded blocks follow.
    let limits = WriteLimits { samples: (3 + n) as u64, ..LIMITS };
    let max = i32::MAX >> (32 - format.bits);
    let data: Vec<Vec<i32>> = (0..format.channels)
        .map(|c| {
            (0..3 + n)
                .map(|i| match i % 4 {
                    0 => max,
                    1 => !max,
                    _ => i as i32 - i32::from(c),
                })
                .collect()
        })
        .collect();
    let head: Vec<_> = data.iter().map(|p| &p[..3]).collect();
    let tail: Vec<_> = data.iter().map(|p| &p[3..]).collect();
    let all: Vec<_> = data.iter().map(Vec::as_slice).collect();
    configured(format, limits, |w| {
        let mut sink = Vec::new();
        drive(w.open(None, &[]).unwrap(), &mut sink, Complete).unwrap();
        drive(w.append(&head).unwrap(), &mut sink, Complete).unwrap();
        let cause = w.append(&all).err().unwrap();
        assert_eq!(cause.rule, "W.Fit");
        assert_eq!(w.refusal(), Some(WriteLimit::Samples));
        for wrong in [0, 2, 4, 3 * u64::from(format.channels), 3 + (1_u64 << 32), u64::MAX] {
            if wrong != 3 {
                assert_eq!(w.retry_append(wrong, &tail).err().unwrap().rule, "W.State");
                assert_eq!(w.samples(), 3);
                assert_eq!(w.finish().err().unwrap(), cause);
            }
        }
        assert_eq!(w.retry_append(3, &[]).err().unwrap().rule, "W.Range");
        assert_eq!(w.samples(), 3);
        assert_eq!(w.append(&head).err().unwrap(), cause);
        assert_eq!(w.refusal(), Some(WriteLimit::Samples));
        drive(w.retry_append(3, &tail).unwrap(), &mut sink, Complete).unwrap();
        assert_eq!(w.samples(), limits.samples);
        let report = drive(w.finish().unwrap(), &mut sink, Complete).unwrap();
        assert_eq!(report.samples, limits.samples);
        assert_eq!(report.frames, limits.samples.div_ceil(4096));
        assert_eq!(sink, encode(format, limits, &all));
    });
}

#[test]
fn missing_planes_hold_the_accepted_frame() {
    session(WORK, |w| {
        let mut sink = Vec::new();
        drive(w.open(None, &[]).unwrap(), &mut sink, Complete).unwrap();
        drive(w.append(&[&[7], &[-7]]).unwrap(), &mut sink, Complete).unwrap();
        let cause = w.append(&[]).err().unwrap();
        assert_eq!(cause.rule, "W.Range");
        assert_eq!(w.samples(), 1);
        assert_eq!(w.finish().err().unwrap(), cause);
        let prefix = drive(w.finish_prefix().unwrap(), &mut sink, Complete).unwrap();
        assert_eq!(prefix.summary.samples, 1);
        assert_eq!(sink, reference(&[7], &[-7]));
    });
}

#[test]
fn refusal_identifies_the_offending_plane() {
    for channels in [2, 8] {
        let format = Format { channels, ..STEREO };
        for channel in 0..channels {
            for bad in [&[0, 32768][..], &[0, -32769], &[0]] {
                // Lengths are compared with the first plane.
                if channel == 0 && bad.len() == 1 {
                    continue;
                }
                configured(format, LIMITS, |w| {
                    let mut sink = Vec::new();
                    drive(w.open(None, &[]).unwrap(), &mut sink, Complete).unwrap();
                    let mut planes = vec![&[0, 1][..]; usize::from(channels)];
                    planes[usize::from(channel)] = bad;
                    let cause = w.append(&planes).err().unwrap();
                    assert_eq!((cause.rule, cause.channel), ("W.Range", Some(channel)));
                    let retry = w.retry_append(0, &planes).err().unwrap();
                    assert_eq!((retry.rule, retry.channel), ("W.Range", Some(channel)));
                    assert_eq!(w.samples(), 0);
                    assert_eq!(w.finish().err().unwrap(), cause);
                });
            }
        }
    }
}

#[test]
fn retry_units_and_block_boundaries() {
    for bits in [16, 20, 24, 32] {
        for channels in 1..=8 {
            for effort in [Effort::Fast, Effort::Balanced] {
                retry_trace(Format { bits, channels, effort, ..STEREO }, 13);
            }
        }
    }
    for n in [4092, 4093, 4094, 4095, 4096, 4097, 8192, 8209] {
        retry_trace(STEREO, n);
    }
}

#[test]
fn poisoned_second_write_does_not_commit_part_of_a_retry() {
    let audio = vec![4; 8191];
    for exit in [DropWrite, ForgetWrite, Negative, Missing] {
        session(WORK, |w| {
            let mut m = Model::default();
            m.check(w, Open, Complete);
            m.check(w, Append(Audio(1)), Complete);
            m.check(w, Append(BadCount), Complete);
            {
                let planes: &[&[i32]] = &[&audio, &audio];
                let mut op = w.retry_append(1, planes).unwrap();
                let WriteStep::Write { offset, bytes } = op.step(None).unwrap() else {
                    panic!("missing first block");
                };
                assert_eq!(offset, m.sink.len() as u64);
                m.sink.extend_from_slice(bytes);
                assert!(matches!(op.step(Some(true)).unwrap(), WriteStep::Write { .. }));
                match exit {
                    DropWrite => {}
                    ForgetWrite => {
                        let _forgotten = ManuallyDrop::new(op);
                    }
                    _ => {
                        let reply = matches!(exit, Negative).then_some(false);
                        assert_eq!(op.step(reply).err().unwrap().rule, "I.Write");
                    }
                }
            }
            m.poisoned = true;
            assert_eq!(w.samples(), 1);
            for call in [Open, Append(Audio(1)), Retry(Audio(1), true), Finish, Salvage] {
                m.check(w, call, Complete);
            }
        });
    }
}

#[test]
fn interruptions_at_open_and_both_finishes() {
    for call in [Open, Finish, Salvage] {
        for exit in [DropBefore, ForgetBefore, EarlyReply, DropWrite, ForgetWrite, Negative, Missing] {
            session(WORK, |w| {
                let mut m = Model::default();
                if !matches!(call, Open) {
                    m.check(w, Open, Complete);
                    m.check(w, Append(Audio(2)), Complete);
                    if matches!(call, Salvage) {
                        m.check(w, Append(Ragged), Complete);
                    }
                }
                m.check(w, call, exit);
                m.check(w, call, Complete);
                if matches!(call, Open) {
                    m.check(w, Append(Audio(2)), Complete);
                }
                m.check(w, Finish, Complete);
                m.check(w, Salvage, Complete);
            });
        }
    }
}

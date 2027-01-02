//! Synthetic recovery oracle. Only completed submissions enter the reference planes.
use std::mem::ManuallyDrop;
use transit_audio_file_flac::*;

const CAP: u64 = 8192;
const WORK: u64 = 1_000_000_000;

fn session<T>(work: u64, run: impl FnOnce(&mut Writer<'_>) -> T) -> T {
    let format = Format { rate: 48_000, channels: 2, bits: 16, effort: Effort::Fast, mask: None };
    let limits = WriteLimits { samples: CAP, extent: 100_000, requests: 256, bytes: 200_000, work, metadata: 4096 };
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
    session(WORK, |w| {
        let mut bytes = Vec::new();
        drive(w.open(None, &[]).unwrap(), &mut bytes, Complete).unwrap();
        drive(w.append(&[left, right]).unwrap(), &mut bytes, Complete).unwrap();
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

#[test]
fn refused_empty_does_not_hold_the_reserved_tail() {
    // Locate the first budget admitting one sample per channel, including
    // its finish reservation. Even inspecting two empty planes costs work.
    let mut low = 0;
    let mut high = WORK;
    while low < high {
        let mid = (low + high) / 2;
        let admitted = session(mid, |w| {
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
    session(high, |w| {
        let mut m = Model::default();
        m.check(w, Open, Complete);
        m.check(w, Append(Audio(1)), Complete);
        assert_eq!(w.append(&[&[], &[]]).err().unwrap().rule, "W.Fit");
        assert_eq!(w.refusal(), Some(WriteLimit::Work));
        assert_eq!(w.samples(), 1);
        m.check(w, Finish, Complete);
    });
}

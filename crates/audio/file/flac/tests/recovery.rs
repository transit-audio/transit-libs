use transit_audio_file_flac::{Effort, Fault, Format, Operation, Point, WriteLimits, WriteSpace, WriteStep, Writer, prefix42, requirements};

fn complete<T>(mut op: Operation<'_, '_, T>, file: &mut Vec<u8>) -> T {
    let mut ack = None;
    loop {
        match op.step(ack).unwrap() {
            WriteStep::Done(value) => return value,
            WriteStep::Write { offset, bytes } => {
                let start = usize::try_from(offset).unwrap();
                assert!(start <= file.len());
                let end = start + bytes.len();
                file.resize(file.len().max(end), 0);
                file[start..end].copy_from_slice(bytes);
                ack = Some(true);
            }
        }
    }
}

fn session(run: impl FnOnce(&mut Writer<'_>, &mut Vec<u8>)) -> Vec<u8> {
    let format = Format { channels: 1, bits: 16, rate: 48_000, effort: Effort::Fast, mask: None };
    let limits = WriteLimits { samples: 4096, extent: 65_536, requests: 128, bytes: 131_072, work: 100_000_000, metadata: 4096 };
    let need = requirements(format).unwrap();
    let space = WriteSpace {
        pending: &mut vec![0; need.pending],
        encoded: &mut vec![0; need.encoded],
        scratch: &mut vec![0; need.scratch],
        points: &mut [Point::default(); 2],
    };
    let mut w = Writer::new(format, limits, space).unwrap();
    let mut file = Vec::new();
    complete(w.open(None, &[]).unwrap(), &mut file);
    run(&mut w, &mut file);
    file
}

fn clean(words: &[i32]) -> Vec<u8> {
    session(|w, file| {
        complete(w.append(&[words]).unwrap(), file);
        complete(w.finish().unwrap(), file);
    })
}

fn fault<T>(result: Result<T, Fault>) -> Fault {
    result.err().expect("expected refusal before any write")
}

#[test]
fn failed_retries_preserve_the_first_limit_until_split_commit() {
    let recovered = session(|w, file| {
        let next = &[7, -8][..];
        assert_eq!(fault(w.retry_append(0, &[next])).rule, "W.State");
        complete(w.append(&[&[300]]).unwrap(), file);
        let _ = w.append(&[&[0; 4096]]);
        let cost = w.cost();
        let cause = fault(w.finish());
        assert_eq!(cause.rule, "W.Fit");
        assert!(w.refusal().is_some());
        assert_eq!(fault(w.append(&[next])), cause);
        assert_eq!(fault(w.append(&[&[]])), cause);
        assert_eq!(fault(w.retry_append(2, &[next])).rule, "W.State");
        assert_eq!(fault(w.retry_append(1, &[&[]])).rule, "W.State");
        assert_eq!(w.cost(), cost);
        assert_eq!(fault(w.retry_append(1, &[&[32768]])).rule, "W.Range");
        assert_ne!(w.cost(), cost);
        let charged = w.cost();
        assert_eq!(fault(w.finish()), cause);
        assert!(w.refusal().is_some());
        assert_eq!(w.cost(), charged);
        assert_eq!(w.samples(), 1);
        complete(w.retry_append(1, &[next]).unwrap(), file);
        complete(w.append(&[&[9]]).unwrap(), file);
        let summary = complete(w.finish().unwrap(), file);
        assert_eq!(summary.samples, 4);
        assert_eq!(summary.end, file.len() as u64);
    });
    assert_eq!(recovered, clean(&[300, 7, -8, 9]));
}

#[test]
fn abandoned_submission_and_retry_leave_only_the_accepted_tail() {
    let prefix = session(|w, file| {
        complete(w.append(&[&[-32000, 64]]).unwrap(), file);
        {
            let _unstarted = w.append(&[&[14]]).unwrap();
        }
        assert_eq!(fault(w.finish()).rule, "W.Unfinished");
        {
            let _unstarted = w.retry_append(2, &[&[15]]).unwrap();
        }
        assert_eq!(fault(w.append(&[&[16]])).rule, "W.Unfinished");
        assert_eq!(w.samples(), 2);
        assert!(!w.poisoned());
        let prefix = complete(w.finish_prefix().unwrap(), file);
        assert_eq!(prefix.summary.samples, 2);
        assert_eq!(prefix.summary.end, file.len() as u64);
        assert_eq!(prefix42(file).unwrap().total(), Some(2));
    });
    assert_eq!(prefix, clean(&[-32000, 64]));
}

#[test]
fn empty_prefix_does_not_clear_a_refusal_and_failed_tail_is_terminal() {
    session(|w, file| {
        let cause = fault(w.append(&[&[-32769]]));
        assert_eq!(cause.rule, "W.Range");
        assert_eq!(fault(w.finish_prefix()).rule, "W.Empty");
        assert_eq!(fault(w.finish()), cause);
        complete(w.retry_append(0, &[&[-32768]]).unwrap(), file);
        assert_eq!(fault(w.append(&[&[65535]])).rule, "W.Range");
        {
            let mut op = w.finish_prefix().unwrap();
            let WriteStep::Write { offset, .. } = op.step(None).unwrap() else {
                panic!("expected pending audio");
            };
            assert_eq!(offset, file.len() as u64);
            assert_eq!(fault(op.step(Some(false))).rule, "I.Write");
        }
        assert!(w.poisoned());
        assert_eq!(fault(w.finish()).rule, "I.Write");
        assert_eq!(fault(w.finish_prefix()).rule, "I.Write");
        assert_eq!(fault(w.retry_append(1, &[&[0]])).rule, "I.Write");
    });
}

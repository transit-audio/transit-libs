use super::q_adapter::*;
use super::q_fixtures::*;
use super::q_model::*;
use core::ops::Range;
use transit_audio_file_wav as wav;

pub fn dimension(d: Dimension) -> wav::Dimension {
    match d {
        Dimension::Windows => wav::Dimension::Windows,
        Dimension::Seeks => wav::Dimension::Seeks,
        Dimension::Travel => wav::Dimension::Travel,
        Dimension::Extent => wav::Dimension::Extent,
        Dimension::Chunks => wav::Dimension::Chunks,
        Dimension::Entries => wav::Dimension::Entries,
        Dimension::Descriptors => wav::Dimension::Descriptors,
        Dimension::Metadata => wav::Dimension::Metadata,
        Dimension::RequestedFrames => wav::Dimension::Frames,
        Dimension::OfferedBytes => wav::Dimension::Offered,
        Dimension::Scratch => wav::Dimension::Scratch,
        Dimension::Examined => wav::Dimension::Examined,
        Dimension::Bypassed => wav::Dimension::Bypassed,
        Dimension::Findings => wav::Dimension::Findings,
        Dimension::Work => wav::Dimension::Work,
    }
}

fn observed_dimension(d: &wav::Dimension) -> Dimension {
    match d {
        wav::Dimension::Windows => Dimension::Windows,
        wav::Dimension::Seeks => Dimension::Seeks,
        wav::Dimension::Travel => Dimension::Travel,
        wav::Dimension::Extent => Dimension::Extent,
        wav::Dimension::Chunks => Dimension::Chunks,
        wav::Dimension::Entries => Dimension::Entries,
        wav::Dimension::Descriptors => Dimension::Descriptors,
        wav::Dimension::Metadata => Dimension::Metadata,
        wav::Dimension::Frames => Dimension::RequestedFrames,
        wav::Dimension::Offered => Dimension::OfferedBytes,
        wav::Dimension::Scratch => Dimension::Scratch,
        wav::Dimension::Examined => Dimension::Examined,
        wav::Dimension::Bypassed => Dimension::Bypassed,
        wav::Dimension::Findings => Dimension::Findings,
        wav::Dimension::Work => Dimension::Work,
        _ => panic!("unrecognized public resource dimension"),
    }
}

pub fn limits(m: Meter) -> wav::Limits {
    let mut result = wav::Limits::UNLIMITED;
    for d in ORDER {
        result = result.with(dimension(d), m.get(d));
    }
    result
}

pub fn usage(u: &wav::Usage) -> Meter {
    let mut result = Meter::ZERO;
    for d in ORDER {
        result.set(d, u.get(dimension(d)));
    }
    result
}

pub fn span(r: Range<u64>) -> wav::Span {
    wav::Span { start: r.start, end: r.end }
}

pub fn range(s: &wav::Span) -> Range<u64> {
    s.start..s.end
}

fn arithmetic(a: &wav::Arithmetic) -> ArithmeticKind {
    match a {
        wav::Arithmetic::Address => ArithmeticKind::Address,
        wav::Arithmetic::Counter => ArithmeticKind::Counter,
        wav::Arithmetic::Host => ArithmeticKind::Host,
        wav::Arithmetic::Field => ArithmeticKind::Field,
        _ => panic!("unrecognized public arithmetic condition"),
    }
}

fn denial(r: &wav::Refusal) -> Denial {
    Denial { dimension: observed_dimension(&r.dimension), used: r.used, additional: r.additional, ceiling: r.ceiling, storage: r.storage }
}

pub fn access_error(e: wav::AccessError) -> AccessFailure {
    use wav::AccessError as A;
    match e {
        A::Stale => AccessFailure::Stale,
        A::Unclean => AccessFailure::Unclean,
        A::Occurrence => AccessFailure::Occurrence,
        A::Reversed => AccessFailure::Reversed,
        A::Unproved => AccessFailure::Unproved,
        A::Misaligned => AccessFailure::Misaligned,
        A::PastEnd => AccessFailure::PastEnd,
        A::BeforeStart => AccessFailure::BeforeStart,
        A::WrongFrame { expected } => AccessFailure::WrongFrame { expected },
        A::WrongWindow { required } => AccessFailure::WrongWindow { required },
        A::ShortStorage { end, required } => AccessFailure::ShortStorage { end, required },
        A::Capacity { available, required } => AccessFailure::Capacity { available, required },
        A::Fragment => AccessFailure::Fragment,
        A::Arithmetic(a) => AccessFailure::Arithmetic(arithmetic(&a)),
        A::Refused(r) => AccessFailure::Refused(denial(&r)),
        _ => panic!("unrecognized public access error"),
    }
}

pub fn state(c: &wav::Cursor<'_>) -> CursorState {
    let p = c.position();
    CursorState { frame: p.frame, required: p.required, pending: p.pending, usage: usage(&c.usage()) }
}

pub fn need(n: &wav::Need) -> InputNeed {
    match n {
        wav::Need::Bytes(s) => InputNeed::Bytes(range(s)),
        wav::Need::Presence(s) => InputNeed::Presence(range(s)),
        wav::Need::End(at) => InputNeed::End(*at),
    }
}

pub fn status(s: &wav::Status) -> Status {
    use wav::Stop as S;
    match s {
        wav::Status::Complete => Status::Complete,
        wav::Status::Need(n) => Status::Need(need(n)),
        wav::Status::Stopped(stop) => match stop {
            S::Partial => Status::Partial,
            S::Unresolved => Status::Unresolved,
            S::Cancelled => Status::Cancelled,
            S::Io => Status::Io,
            S::PromisedBytes => Status::PromisedBytes,
            S::Refused(r) => Status::Refused(denial(r)),
            S::Arithmetic(a) => Status::Arithmetic(arithmetic(a)),
            _ => panic!("unrecognized public inspection stop"),
        },
    }
}

pub fn input_error(e: wav::InputError) -> SubmissionError {
    use wav::InputError as E;
    match e {
        E::Stale => SubmissionError::Stale,
        E::State => SubmissionError::State,
        E::Reversed => SubmissionError::Reversed,
        E::WrongWindow(n) => SubmissionError::WrongWindow(need(&n)),
        E::Contradiction => SubmissionError::Contradiction,
        E::Arithmetic(a) => SubmissionError::Arithmetic(arithmetic(&a)),
        _ => panic!("unrecognized public input error"),
    }
}

macro_rules! variant_names {
    ($value:expr, $ty:ident, $($name:ident),+ $(,)? $(; $unknown:literal)?) => {
        match $value {
            $(wav::$ty::$name => stringify!($name),)+
            $(_ => panic!($unknown),)?
        }
    };
}

fn reason(r: &wav::Reason) -> &'static str {
    variant_names!(
        r,
        Reason,
        Family,
        FormType,
        SmallForm,
        FormPastEnd,
        Trailer,
        RiffFormEscape,
        RiffChildEscape,
        ShortHeader,
        ChildOverrun,
        MissingPad,
        TruncatedFamily,
        TruncatedFormSize,
        TruncatedType,
        TruncatedHeader,
        TruncatedPayload,
        TruncatedPad,
        MissingDs64,
        LateDs64,
        RepeatedDs64,
        ShortDs64,
        Ds64Length,
        Ds64Escape,
        OuterMarker,
        DataMarker,
        FormConflict,
        DataConflict,
        UnresolvedSize,
        AmbiguousSize,
        UnusedEntry,
        MissingFormat,
        MissingData,
        RepeatedFormat,
        RepeatedData,
        Reversed,
        Segmented,
        ShortFormat,
        PartialExtension,
        ExtensionOverrun,
        ShortExtensible,
        ShortExtensibleExtension,
        UnsupportedTag,
        UnsupportedSubtype,
        UnsupportedWidth,
        Bw64Representation,
        InvalidPrecision,
        ZeroChannels,
        ZeroRate,
        ZeroAlignment,
        ZeroWidth,
        AlignmentOverflow,
        AlignmentMismatch,
        ByteRateOverflow,
        ByteRateMismatch,
        MaskRange,
        IncompleteFrame,
        ShortFact,
        RepeatedFact,
        MissingFact,
        MissingFloatFact,
        UnresolvedFact,
        CountConflict, FactFrames, ExtendedFrames,
        ; "unrecognized public diagnostic reason"
    )
}

fn scope(s: &wav::Scope) -> &'static str {
    variant_names!(
        s,
        Scope,
        Family,
        OuterSize,
        FormType,
        ChildHeader,
        Payload,
        Pad,
        Extended,
        Format, Fact, ListType, FinalChecks, SourceEnd, Finished,
        ; "unrecognized public inspection scope"
    )
}

fn value(v: &wav::Value) -> ObservedValue {
    match v {
        wav::Value::None => ObservedValue::None,
        wav::Value::Number(n) => ObservedValue::Number(*n),
        wav::Value::Id(id) => ObservedValue::Id(*id),
        wav::Value::Subtype(id) => ObservedValue::Subtype(*id),
        wav::Value::Range(a, b) => ObservedValue::Range(*a, *b),
        _ => panic!("unrecognized public diagnostic value"),
    }
}

fn finding(f: &wav::Finding) -> Finding {
    Finding { reason: reason(&f.reason), at: f.at, id: f.id, occurrence: f.occurrence, observed: value(&f.observed), required: value(&f.required) }
}

fn family(f: &wav::Family) -> Id {
    match f {
        wav::Family::Riff => *b"RIFF",
        wav::Family::Rf64 => *b"RF64",
        wav::Family::Bw64 => *b"BW64",
        wav::Family::Other(id) => *id,
        _ => panic!("unrecognized public family variant"),
    }
}

fn size(s: &wav::Size) -> (u64, Origin) {
    let origin = match &s.source {
        wav::SizeSource::Inline => Origin::Inline(s.at),
        wav::SizeSource::Form64 | wav::SizeSource::Data64 => Origin::Dedicated(s.at),
        wav::SizeSource::Table(index) => Origin::Table { index: *index, offset: s.at },
        _ => panic!("unrecognized public size source"),
    };
    (s.bytes, origin)
}

pub fn observed_layout(l: &wav::Layout) -> ObservedLayout {
    let representation = match &l.representation {
        wav::Representation::UnsignedPcm => Representation::UnsignedPcm,
        wav::Representation::SignedPcm => Representation::SignedPcm,
        wav::Representation::Float => Representation::Float,
        _ => panic!("unrecognized public sample representation"),
    };
    ObservedLayout {
        representation,
        stored: u16::from(l.stored_bytes),
        valid: l.valid_bits,
        channels: l.channels,
        rate: l.rate,
        stride: l.stride,
        mask: l.mask,
        positions: (0..l.channels).map(|c| l.position(c)).collect(),
    }
}

fn observed_frames(f: &wav::Frames) -> Frames {
    Frames { whole: f.complete, remainder: u64::from(f.remainder) }
}

fn field32(f: &wav::Field<u32>) -> (u64, u32) {
    (f.at, f.value)
}

fn field64(f: &wav::Field<u64>) -> (u64, u64) {
    (f.at, f.value)
}

fn field_id(f: &wav::Field<wav::Id>) -> (u64, Id) {
    (f.at, f.value)
}

fn format_fields(f: &wav::Format) -> Vec<RawField> {
    let mut fields = Vec::new();
    macro_rules! numeric {
        ($member:ident) => {
            if let Some(raw) = &f.$member {
                fields.push(RawField { at: raw.at, bytes: raw.value.to_le_bytes().to_vec() });
            }
        };
    }
    numeric!(tag);
    numeric!(channels);
    numeric!(rate);
    numeric!(byte_rate);
    numeric!(alignment);
    numeric!(bits);
    numeric!(extension);
    numeric!(valid);
    numeric!(mask);
    if let Some(raw) = &f.subtype {
        fields.push(RawField { at: raw.at, bytes: raw.value.to_vec() });
    }
    fields
}

fn record(d: &wav::Descriptor) -> Record {
    Record {
        id: d.id,
        occurrence: d.occurrence,
        header: range(&d.header),
        inline: d.inline.as_ref().map(field32),
        size: d.size.as_ref().map(size),
        payload: d.payload.as_ref().map(range),
        proved: d.proved.as_ref().map(range),
        pad: d.pad.as_ref().map(range),
        pad_proved: d.pad_proved,
        pad_value: d.pad_value,
        fields: d.format.as_ref().map(format_fields).unwrap_or_default(),
        layout: d.format.as_ref().and_then(|f| f.layout.as_ref()).map(observed_layout),
        extra: d.format.as_ref().and_then(|f| f.extra.as_ref()).map(range),
        opaque: d.opaque.as_ref().map(range),
        fact: d.fact.as_ref().map(field32),
        fact_resolved: d.fact_resolved,
        list_type: d.list_type.as_ref().map(field_id),
        declared_frames: d.declared_frames.as_ref().map(observed_frames),
        proved_frames: d.proved_frames.as_ref().map(observed_frames),
    }
}

fn table_record(e: &wav::Entry) -> TableRecord {
    TableRecord { index: e.index, id: field_id(&e.id), size: e.size.as_ref().map(field64), assigned: e.assigned }
}

pub fn snapshot(i: &wav::Inspector<'_>) -> Snapshot {
    let r = i.report();
    let clean = r.clean();
    let records = i.descriptors().iter().map(record).collect::<Vec<_>>();
    let entries = i.entries().iter().map(table_record).collect::<Vec<_>>();
    let findings = i.findings().iter().map(finding).collect::<Vec<_>>();
    assert_eq!(r.descriptors, records.len());
    assert_eq!(r.entries, entries.len());
    assert_eq!(r.retained, findings.len());
    let evidence = Evidence {
        revision: r.revision.0,
        base: r.base,
        end: r.end,
        family: r.family.as_ref().map(|f| (f.at, family(&f.value))),
        inline: r.inline.as_ref().map(field32),
        form_type: r.form_type.as_ref().map(field_id),
        size: r.size.as_ref().map(size),
        form: r.form.as_ref().map(range),
        covered: range(&r.covered),
        walked: range(&r.walked),
        trailer: r.trailer.as_ref().map(range),
        extended: ExtendedFields {
            form: r.extended.form.as_ref().map(field64),
            data: r.extended.data.as_ref().map(field64),
            count: r.extended.count.as_ref().map(field64),
            reserved: r.extended.reserved.as_ref().map(range),
            entries: r.extended.entries.as_ref().map(field32),
        },
        layout: r.layout.as_ref().map(observed_layout),
        audio: r.audio.as_ref().map(range),
        proved_audio: r.proved_audio.as_ref().map(range),
        declared_frames: r.declared_frames.as_ref().map(observed_frames),
        proved_frames: r.proved_frames.as_ref().map(observed_frames),
        stop: r.stop,
        scope: scope(&r.scope),
        records,
        entries,
    };
    Snapshot {
        evidence,
        status: status(&r.status),
        findings,
        omitted: r.omitted,
        total: r.total,
        clean,
        usage: usage(&r.usage),
        needs: Vec::new(),
        submitted: Vec::new(),
        confirmed: Vec::new(),
        input_error: None,
    }
}

pub fn with_inspector<R>(plan: &Plan<'_>, action: impl FnOnce(&mut wav::Inspector<'_>) -> R) -> R {
    assert!(plan.descriptors <= 512);
    assert!(plan.entries <= 512);
    assert!(plan.findings <= 512);

    let mut records = (0..plan.descriptors).map(|_| wav::Descriptor::EMPTY).collect::<Vec<_>>();
    let mut entries = (0..plan.entries).map(|_| wav::Entry::EMPTY).collect::<Vec<_>>();
    let mut findings = (0..plan.findings).map(|_| wav::Finding::EMPTY).collect::<Vec<_>>();

    let mut inspector = wav::Inspector::new(
        wav::Revision(plan.revision),
        plan.source.base(),
        plan.end,
        limits(plan.limits),
        &mut records,
        &mut entries,
        &mut findings,
    )
    .map_err(input_error)
    .expect("fixture inspector construction");
    action(&mut inspector)
}

fn source_slice<'a>(source: Source<'a>, requested: Range<u64>) -> &'a [u8] {
    assert!(requested.start < requested.end);
    match source {
        Source::Dense(f) => f.wire(requested),
        Source::Sparse(f) => {
            let segment = f
                .segments
                .iter()
                .find(|s| {
                    let end = s.start.checked_add(s.bytes.len() as u64).unwrap();
                    s.start <= requested.start && requested.end <= end
                })
                .expect("request reaches unmaterialized sparse storage");
            let a = usize::try_from(requested.start - segment.start).unwrap();
            let b = usize::try_from(requested.end - segment.start).unwrap();
            &segment.bytes[a..b]
        }
    }
}

fn allowed_prefix(requested: &Range<u64>, schedule: &[Range<u64>]) -> Option<Range<u64>> {
    schedule.iter().find_map(|window| {
        if window.start <= requested.start && requested.start < window.end { Some(requested.start..requested.end.min(window.end)) } else { None }
    })
}

fn check_forbidden(plan: &Plan<'_>, requested: &Range<u64>) {
    for forbidden in &plan.forbidden {
        assert!(!intersects(requested, forbidden), "sample request {requested:?} intersects {forbidden:?}");
    }
}

fn accept(result: Result<wav::Status, wav::InputError>, inspector: &wav::Inspector<'_>) -> Result<(), SubmissionError> {
    let returned = result.map_err(input_error)?;
    let current = inspector.report();
    assert_eq!(status(&returned), status(&current.status));
    Ok(())
}

pub fn drive(inspector: &mut wav::Inspector<'_>, plan: &Plan<'_>) -> Snapshot {
    let mut needs = Vec::new();
    let mut submitted = Vec::new();
    let mut confirmed = Vec::new();
    let mut error = None;
    let mut steps = 0usize;
    let mut previous = None;

    loop {
        steps += 1;
        assert!(steps <= 200_000, "inspection harness progress guard");
        let current = inspector.report();
        let Status::Need(n) = status(&current.status) else {
            break;
        };
        needs.push(n.clone());
        let required = match &n {
            InputNeed::Bytes(r) | InputNeed::Presence(r) => r.clone(),
            InputNeed::End(_) => break,
        };
        assert!(required.start < required.end, "empty or reversed input need");

        let progress = (n.clone(), current.covered.end, current.walked.end, current.stop, current.descriptors, current.entries);
        assert_ne!(previous.as_ref(), Some(&progress), "repeated need without observable progress");
        previous = Some(progress);

        if let Some((at, interruption)) = plan.interruption
            && required.start >= at
        {
            let revision = wav::Revision(plan.revision);
            let result = match interruption {
                Interruption::Cancel => inspector.cancel(revision),
                Interruption::Io => inspector.io_failure(revision),
                Interruption::Stale => {
                    let end = required.start.checked_add(1).unwrap();
                    let r = required.start..end;
                    check_forbidden(plan, &r);
                    let bytes = source_slice(plan.source, r.clone());
                    submitted.push(r);
                    inspector.submit(wav::Window { revision: wav::Revision(plan.revision ^ 1), at: required.start, bytes })
                }
            };
            error = accept(result, inspector).err();
            break;
        }

        if matches!(n, InputNeed::Presence(_))
            && let Some(mut r) = allowed_prefix(&required, &plan.confirmations)
        {
            if let Some((at, _)) = plan.interruption {
                r.end = r.end.min(at);
            }
            assert!(r.start < r.end);
            confirmed.push(r.clone());
            let result = inspector.confirm(wav::Revision(plan.revision), span(r));
            if let Err(e) = accept(result, inspector) {
                error = Some(e);
                break;
            }
            continue;
        }

        if matches!(n, InputNeed::Bytes(_)) {
            check_forbidden(plan, &required);
        }

        let mut r = if let Some(schedule) = &plan.windows {
            let Some(prefix) = allowed_prefix(&required, schedule) else {
                break;
            };
            prefix
        } else {
            required.clone()
        };

        if let Some((at, _)) = plan.interruption {
            r.end = r.end.min(at);
        }
        r.end = r.end.min(plan.source.end());
        if let Some(end) = plan.end {
            r.end = r.end.min(end);
        }
        if r.start >= r.end {
            break;
        }

        check_forbidden(plan, &r);
        let bytes = source_slice(plan.source, r.clone());
        submitted.push(r.clone());
        let result = inspector.submit(wav::Window { revision: wav::Revision(plan.revision), at: r.start, bytes });
        if let Err(e) = accept(result, inspector) {
            error = Some(e);
            break;
        }
    }

    let mut result = snapshot(inspector);
    result.needs = needs;
    result.submitted = submitted;
    result.confirmed = confirmed;
    result.input_error = error;
    result
}

pub fn inspect(plan: &Plan<'_>) -> Snapshot {
    with_inspector(plan, |i| drive(i, plan))
}

pub fn select(i: &wav::Inspector<'_>, revision: u64, occurrence: u64, r: Range<u64>) -> Result<wav::Selection, AccessFailure> {
    i.select(wav::Revision(revision), occurrence, span(r)).map_err(access_error)
}

pub fn selected(f: &Image) -> wav::Selection {
    let plan = Plan::guarded(f);
    with_inspector(&plan, |i| {
        let r = drive(i, &plan);
        assert_eq!(r.input_error, None);
        assert_eq!(r.status, Status::Complete);
        assert!(r.clean, "{:?}", r.findings);
        select(i, REVISION, 0, f.audio()).expect("clean full selection")
    })
}

pub fn open_cursor<'a>(selection: &wav::Selection, scratch: &'a mut [u8], budget: Meter) -> Result<wav::Cursor<'a>, AccessFailure> {
    selection.cursor(wav::Revision(REVISION), scratch, limits(budget)).map_err(access_error)
}

pub fn read<'c, 'w>(
    cursor: &'c mut wav::Cursor<'_>,
    revision: u64,
    at: u64,
    bytes: &'w [u8],
    start: u64,
    count: u64,
    capacity: u64,
    end: Option<u64>,
) -> Result<wav::Delivery<'c, 'w>, AccessFailure> {
    cursor
        .read(wav::Window { revision: wav::Revision(revision), at, bytes }, wav::Request { start, count, capacity, confirmed_end: end })
        .map_err(access_error)
}

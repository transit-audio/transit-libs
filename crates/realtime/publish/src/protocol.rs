#[cfg(feature = "arc")]
extern crate alloc;

use crate::Word;
#[cfg(feature = "arc")]
use alloc::sync::Arc;
use core::{ops::Deref, sync::atomic::Ordering::SeqCst};

mod sealed {
    pub trait Stable {}
    impl<T> Stable for &T {}
    #[cfg(feature = "arc")]
    impl<T> Stable for super::Arc<T> {}
}

/// A shared reference or Arc. Other smart pointers could change target after claim.
/// ```compile_fail,E0277
/// use transit_realtime_publish::Handle;
/// struct Local;
/// impl core::ops::Deref for Local {
///     type Target = Self;
///     fn deref(&self) -> &Self { self }
/// }
/// impl Handle for Local {}
/// ```
pub trait Handle: sealed::Stable + Deref {}
impl<T> Handle for &T {}
#[cfg(feature = "arc")]
impl<T> Handle for Arc<T> {}

/// One complete publication, a confirmed absence or an overlapping write.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Read<const N: usize> {
    Value([u64; N], u64),
    Empty(u64),
    Contended,
}

/// One attempt. Failures describe the last sequence load and carry no data.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Observation<const N: usize> {
    Value([u64; N], u64),
    Empty(u64),
    /// Odd on entry or validation.
    Busy,
    /// Validation observed a different even sequence.
    Changed,
}

#[cfg(feature = "test-hooks")]
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum ReadPoint {
    AfterEven,
    BeforeValidation,
}

#[cfg(feature = "test-hooks")]
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum WritePoint {
    AfterOdd,
    BeforeEven,
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub struct Exhausted;
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub struct InvalidAttempts;

/// Fixed-width latest value. Sequence zero denotes initial absence.
pub struct Snapshot<const N: usize> {
    #[cfg(feature = "test-hooks")]
    observe_hook: Option<fn(ReadPoint)>,
    claimed: Word,
    sequence: Word,
    present: Word,
    words: [Word; N],
}

/// Exclusive publication right. Drop releases the right without clearing data.
///
/// ```compile_fail
/// use transit_realtime_publish::Snapshot;
/// let slot = Snapshot::<2>::new().unwrap();
/// let writer = Snapshot::writer(&slot).unwrap();
/// let duplicate = writer.clone();
/// ```
pub struct Writer<const N: usize, H: Handle<Target = Snapshot<N>>>(H);

impl<const N: usize> Snapshot<N> {
    /// Accept 1 through 19 words.
    pub const fn new() -> Option<Self> {
        if N == 0 || N > 19 {
            return None;
        }
        Some(Self {
            #[cfg(feature = "test-hooks")]
            observe_hook: None,
            claimed: Word::new(0),
            sequence: Word::new(0),
            present: Word::new(0),
            words: [const { Word::new(0) }; N],
        })
    }

    /// Test only. Configure [Self::observe] before sharing this fixture.
    /// Every plain observer on this slot can call the function. It may block.
    /// Odd entry skips both points. Pass `None` to remove it.
    #[cfg(feature = "test-hooks")]
    pub fn set_observe_hook(&mut self, hook: Option<fn(ReadPoint)>) {
        self.observe_hook = hook;
    }

    /// Try once during setup. A busy slot returns no writer.
    pub fn writer<H: Handle<Target = Self>>(slot: H) -> Option<Writer<N, H>> {
        slot.claimed.compare_exchange(0, 1, SeqCst, SeqCst).ok()?;
        Some(Writer(slot))
    }

    /// Validate even empty observations. Never return a partial copy.
    pub fn read(&self, attempts: u8) -> Result<Read<N>, InvalidAttempts> {
        if !(1..=16).contains(&attempts) {
            return Err(InvalidAttempts);
        }
        for _ in 0..attempts {
            if let Ok(value) = self.attempt(
                #[cfg(feature = "test-hooks")]
                |_| {},
            ) {
                return Ok(value);
            }
        }
        Ok(Read::Contended)
    }

    /// Validate one observation without retrying or pausing.
    #[inline]
    pub fn observe(&self) -> Observation<N> {
        Self::detail(self.attempt(
            #[cfg(feature = "test-hooks")]
            |point| {
                if let Some(hook) = self.observe_hook {
                    hook(point);
                }
            },
        ))
    }

    /// Test only. The callback can block. Odd entry skips both points.
    #[cfg(feature = "test-hooks")]
    pub fn observe_with(&self, hook: impl FnMut(ReadPoint)) -> Observation<N> {
        Self::detail(self.attempt(hook))
    }

    #[inline]
    fn detail(result: Result<Read<N>, u64>) -> Observation<N> {
        match result {
            Ok(Read::Value(words, seq)) => Observation::Value(words, seq),
            Ok(Read::Empty(seq)) => Observation::Empty(seq),
            Ok(Read::Contended) => unreachable!(),
            Err(last) if last & 1 != 0 => Observation::Busy,
            Err(_) => Observation::Changed,
        }
    }

    #[inline]
    fn attempt(&self, #[cfg(feature = "test-hooks")] mut hook: impl FnMut(ReadPoint)) -> Result<Read<N>, u64> {
        let first = self.sequence.load(SeqCst);
        if first & 1 != 0 {
            return Err(first);
        }
        #[cfg(feature = "test-hooks")]
        hook(ReadPoint::AfterEven);
        let value = if self.present.load(SeqCst) == 0 {
            Read::Empty(first)
        } else {
            Read::Value(core::array::from_fn(|i| self.words[i].load(SeqCst)), first)
        };
        #[cfg(feature = "test-hooks")]
        hook(ReadPoint::BeforeValidation);
        let last = self.sequence.load(SeqCst);
        if last == first { Ok(value) } else { Err(last) }
    }
}

impl<const N: usize, H: Handle<Target = Snapshot<N>>> Writer<N, H> {
    pub fn publish(&mut self, words: &[u64; N]) -> Result<u64, Exhausted> {
        self.write(
            Some(words),
            #[cfg(feature = "test-hooks")]
            |_| {},
        )
    }
    pub fn publish_empty(&mut self) -> Result<u64, Exhausted> {
        self.write(
            None,
            #[cfg(feature = "test-hooks")]
            |_| {},
        )
    }
    /// Test only. None publishes absence. Discard the slot if the hook unwinds.
    /// The sequence stays odd and subsequent writes return `Err(Exhausted)`,
    /// the same error as sequence exhaustion.
    #[cfg(feature = "test-hooks")]
    pub fn publish_with(&mut self, words: Option<&[u64; N]>, hook: impl FnMut(WritePoint)) -> Result<u64, Exhausted> {
        self.write(words, hook)
    }
    fn write(&mut self, words: Option<&[u64; N]>, #[cfg(feature = "test-hooks")] mut hook: impl FnMut(WritePoint)) -> Result<u64, Exhausted> {
        let slot = &*self.0;
        let next = slot.sequence.load(SeqCst).checked_add(2).ok_or(Exhausted)?;
        #[cfg(feature = "test-hooks")]
        if next & 1 != 0 {
            // A previous callback unwound. Never turn the odd marker into a readable sequence.
            return Err(Exhausted);
        }
        slot.sequence.store(next - 1, SeqCst);
        #[cfg(feature = "test-hooks")]
        hook(WritePoint::AfterOdd);
        slot.present.store(u64::from(words.is_some()), SeqCst);
        if let Some(values) = words {
            for (word, &value) in slot.words.iter().zip(values) {
                word.store(value, SeqCst);
            }
        }
        #[cfg(feature = "test-hooks")]
        hook(WritePoint::BeforeEven);
        slot.sequence.store(next, SeqCst);
        Ok(next)
    }
}
impl<const N: usize, H: Handle<Target = Snapshot<N>>> Drop for Writer<N, H> {
    fn drop(&mut self) {
        self.0.claimed.store(0, SeqCst);
    }
}

/// One completed result per generation. The top 62 bits identify the generation.
pub struct Terminal<const N: usize> {
    owner: Word,
    producer: Word,
    control: Word,
    words: [Word; N],
}
const PENDING: u64 = 1;
const WON: u64 = 2;
const CLOSED: u64 = 3;
pub const MAX_GENERATION: u64 = u64::MAX >> 2;

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Outcome<const N: usize> {
    Pending,
    Won([u64; N]),
    Closed,
    Stale,
}
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum OpenError {
    InvalidGeneration,
    NotNewer,
    Pending,
}

/// ```compile_fail,E0599
/// use transit_realtime_publish::Terminal;
/// let t = Terminal::<1>::new().unwrap();
/// let _duplicate = Terminal::owner(&t).unwrap().clone();
/// ```
/// ```compile_fail,E0423
/// use transit_realtime_publish::{Owner, Terminal};
/// let t = Terminal::<1>::new().unwrap();
/// let _fabricated = Owner::<1,_>(&t);
/// ```
pub struct Owner<const N: usize, H: Handle<Target = Terminal<N>>>(H);
/// ```compile_fail,E0599
/// use transit_realtime_publish::Terminal;
/// let t = Terminal::<1>::new().unwrap();
/// let _duplicate = Terminal::producer(&t).unwrap().clone();
/// ```
pub struct Producer<const N: usize, H: Handle<Target = Terminal<N>>>(H);

#[inline]
fn key(generation: u64) -> Option<u64> {
    (1..=MAX_GENERATION).contains(&generation).then_some(generation << 2)
}

impl<const N: usize> Terminal<N> {
    pub const fn new() -> Option<Self> {
        if N == 0 || N > 19 {
            return None;
        }
        Some(Self { owner: Word::new(0), producer: Word::new(0), control: Word::new(0), words: [const { Word::new(0) }; N] })
    }
    pub fn owner<H: Handle<Target = Self>>(slot: H) -> Option<Owner<N, H>> {
        slot.owner.compare_exchange(0, 1, SeqCst, SeqCst).ok()?;
        Some(Owner(slot))
    }
    pub fn producer<H: Handle<Target = Self>>(slot: H) -> Option<Producer<N, H>> {
        slot.producer.compare_exchange(0, 1, SeqCst, SeqCst).ok()?;
        Some(Producer(slot))
    }
    /// A concurrent reopen invalidates a copied result.
    pub fn read(&self, generation: u64) -> Outcome<N> {
        let Some(base) = key(generation) else { return Outcome::Stale };
        let first = self.control.load(SeqCst);
        if first >> 2 != generation {
            return Outcome::Stale;
        }
        match first - base {
            PENDING => Outcome::Pending,
            WON => {
                let words = core::array::from_fn(|i| self.words[i].load(SeqCst));
                if self.control.load(SeqCst) == first { Outcome::Won(words) } else { Outcome::Stale }
            }
            _ => Outcome::Closed,
        }
    }
}

impl<const N: usize, H: Handle<Target = Terminal<N>>> Owner<N, H> {
    /// Finalize the prior terminal result before reopening.
    pub fn open(&mut self, generation: u64) -> Result<(), OpenError> {
        let base = key(generation).ok_or(OpenError::InvalidGeneration)?;
        let old = self.0.control.load(SeqCst);
        if base <= old {
            return Err(OpenError::NotNewer);
        }
        if old & 3 == PENDING {
            return Err(OpenError::Pending);
        }
        self.0.control.store(base | PENDING, SeqCst);
        Ok(())
    }
    #[must_use]
    pub fn close(&mut self, generation: u64) -> bool {
        let Some(base) = key(generation) else { return false };
        self.0.control.compare_exchange(base | PENDING, base | CLOSED, SeqCst, SeqCst).is_ok()
    }
}
impl<const N: usize, H: Handle<Target = Terminal<N>>> Producer<N, H> {
    /// A failed precheck must precede any store to an already winning area.
    #[must_use]
    pub fn claim(&mut self, generation: u64, words: &[u64; N]) -> bool {
        let Some(base) = key(generation) else { return false };
        let slot = &*self.0;
        if slot.control.load(SeqCst) != base | PENDING {
            return false;
        }
        for (word, &value) in slot.words.iter().zip(words) {
            word.store(value, SeqCst);
        }
        slot.control.compare_exchange(base | PENDING, base | WON, SeqCst, SeqCst).is_ok()
    }
}
impl<const N: usize, H: Handle<Target = Terminal<N>>> Drop for Owner<N, H> {
    fn drop(&mut self) {
        self.0.owner.store(0, SeqCst);
    }
}
impl<const N: usize, H: Handle<Target = Terminal<N>>> Drop for Producer<N, H> {
    fn drop(&mut self) {
        self.0.producer.store(0, SeqCst);
    }
}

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

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub struct Exhausted;
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub struct InvalidAttempts;

/// Fixed-width latest value. Sequence zero denotes initial absence.
pub struct Snapshot<const N: usize> {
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
        Some(Self { claimed: Word::new(0), sequence: Word::new(0), present: Word::new(0), words: [const { Word::new(0) }; N] })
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
            let first = self.sequence.load(SeqCst);
            if first & 1 != 0 {
                continue;
            }
            let value = if self.present.load(SeqCst) == 0 {
                Read::Empty(first)
            } else {
                Read::Value(core::array::from_fn(|i| self.words[i].load(SeqCst)), first)
            };
            if self.sequence.load(SeqCst) == first {
                return Ok(value);
            }
        }
        Ok(Read::Contended)
    }
}

impl<const N: usize, H: Handle<Target = Snapshot<N>>> Writer<N, H> {
    pub fn publish(&mut self, words: &[u64; N]) -> Result<u64, Exhausted> {
        self.write(Some(words))
    }
    pub fn publish_empty(&mut self) -> Result<u64, Exhausted> {
        self.write(None)
    }
    fn write(&mut self, words: Option<&[u64; N]>) -> Result<u64, Exhausted> {
        let slot = &*self.0;
        let next = slot.sequence.load(SeqCst).checked_add(2).ok_or(Exhausted)?;
        slot.sequence.store(next - 1, SeqCst);
        slot.present.store(u64::from(words.is_some()), SeqCst);
        if let Some(values) = words {
            for (word, &value) in slot.words.iter().zip(values) {
                word.store(value, SeqCst);
            }
        }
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

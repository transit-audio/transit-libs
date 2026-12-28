use crate::{Error, History};

impl<'a> History<'a> {
    /// Appends samples in chronological order, oldest first.
    ///
    /// The resulting history is logically equivalent to calling
    /// [`History::advance`] once for each sample in slice order.
    /// Every sample bit is preserved.
    ///
    /// An empty slice leaves the history unchanged. When the input
    /// length is at least the capacity, only the most recent
    /// capacity-sized suffix needs to be copied.
    ///
    /// For an input of length `B` and capacity `N`, this operation
    /// takes `O(min(B, N) + 1)` time and constant auxiliary space.
    #[inline]
    pub fn append(&mut self, samples: &[f32]) {
        let count = samples.len();
        let capacity = self.storage.len();

        if count == 0 {
            return;
        }

        if count >= capacity {
            self.storage.copy_from_slice(&samples[count - capacity..]);
            self.next = 0;
            self.filled = capacity;
            return;
        }

        let remaining = capacity - self.next;
        let first = count.min(remaining);

        self.storage[self.next..self.next + first].copy_from_slice(&samples[..first]);

        if count >= remaining {
            let second = count - first;
            self.storage[..second].copy_from_slice(&samples[first..]);
            self.next = second;
        } else {
            self.next += count;
        }

        self.filled += count.min(capacity - self.filled);
    }

    /// Reads a chronological block without changing history.
    ///
    /// For a destination of length `B` greater than zero, the first
    /// output has age `newest_age + B - 1` and the last output has
    /// age `newest_age`. Samples preceding construction or the latest
    /// reset are positive zero. Stored samples retain every bit.
    ///
    /// An empty destination succeeds for every valid integer age.
    ///
    /// After appending a nonempty block of `B` samples, a delay of `D`
    /// samples uses newest age `D + 1`. The caller must provision at
    /// least `D + B` history slots and avoid overflow when computing
    /// these quantities.
    ///
    /// A block longer than capacity may be appended and followed by
    /// a read of a shorter retained tail.
    ///
    /// This operation takes `O(B + 1)` time and constant auxiliary
    /// space, independently of unused capacity.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidAge`] if `newest_age` is zero or greater
    /// than capacity, including when the destination is empty.
    ///
    /// For a valid age, returns [`Error::InvalidAge`] if the destination
    /// length exceeds `capacity - newest_age + 1`.
    ///
    /// All bounds are checked before writing any output. Rejection
    /// leaves both the destination and history unchanged.
    #[inline]
    pub fn read_block(&self, newest_age: usize, destination: &mut [f32]) -> Result<(), Error> {
        self.validate_age(newest_age)?;

        let capacity = self.storage.len();
        let count = destination.len();
        let newer = newest_age - 1;

        if count > capacity - newer {
            return Err(Error::InvalidAge);
        }

        if count == 0 {
            return Ok(());
        }

        let available = self.filled.saturating_sub(newer);
        let stored = count.min(available);
        let silent = count - stored;

        destination[..silent].fill(0.0);

        if stored == 0 {
            return Ok(());
        }

        // The validated extent bounds this sum by capacity.
        let oldest = newer + stored;
        let start = if oldest <= self.next { self.next - oldest } else { capacity - (oldest - self.next) };

        let output = &mut destination[silent..];
        let first = stored.min(capacity - start);

        output[..first].copy_from_slice(&self.storage[start..start + first]);
        output[first..].copy_from_slice(&self.storage[..stored - first]);

        Ok(())
    }
}

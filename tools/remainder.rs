        if !remaining.is_empty() {
            self.remainder(bytes,remaining,channels)?;
        }
        let p = self.progress();
        if eof && self.consumed == bytes.len() && let Some(missing) = p.need {
            return Err(ReadError::Input(Error::Truncated(missing)));
        }
        Ok(p)
    }

    #[inline(never)]
    fn remainder(&mut self, bytes:&[u8], remaining:&mut [Sample], channels:usize)
        -> core::result::Result<(),ReadError> {
        let width = usize::from(self.layout.sample_bytes);
        let shift = 8*self.layout.sample_bytes-self.layout.precision;
        let little = self.layout.encoding == Encoding::SignedLittle;
        let low = if little { 0 } else { width-1 };
        for dest in remaining.chunks_exact_mut(channels) {
            if self.frame == self.layout.frames { break; }
            let n = (bytes.len()-self.consumed).min(self.scratch.len()-self.fill);
            self.meter.examine(n as u64).map_err(ReadError::Input)?;
            self.scratch[self.fill..self.fill+n].copy_from_slice(&bytes[self.consumed..self.consumed+n]);
            self.fill += n;
            self.consumed += n;
            if self.fill < self.scratch.len() { break; }
            if shift != 0 && let Some(channel) = self.scratch.chunks_exact(width).position(|s| s[low] & ((1<<shift)-1) != 0) {
                let loc = Location { frame:self.frame, channel:channel as u16 };
                self.warning.get_or_insert(loc);
                if self.padding == Padding::Reject {
                    self.rejected = Some(loc);
                    return Err(ReadError::Noncanonical(loc));
                }
            }
            for (slot,src) in dest.iter_mut().zip(self.scratch.chunks_exact(width)) {
                // Visit the most significant byte first in either file order.
                let push = |word:u64, &byte:&u8| (word << 8) | u64::from(byte);
                let word = if little {
                    src.iter().rev().fold(0,push)
                } else {
                    src.iter().fold(0,push)
                };
                *slot = match self.layout.encoding {
                    Encoding::Float32 => Sample::Float32(word as u32),
                    Encoding::Float64 => Sample::Float64(word),
                    _ => Sample::Signed(((word as i32) << (32-width*8)) >> (32-self.layout.precision)),
                };
            }
            self.fill = 0;
            self.frame += 1;
            self.produced += 1;
        }
        Ok(())
    }

    #[inline(never)]
    fn integer_block<'b>(&mut self, bytes:&[u8], out:&'b mut [Sample], channels:usize)
        -> core::result::Result<&'b mut [Sample],ReadError> {
        let remaining = match (self.layout.encoding,self.layout.precision) {
            // Insert narrow16.rs, narrow32.rs or both here.
            _ => out,
        };
        Ok(remaining)
    }

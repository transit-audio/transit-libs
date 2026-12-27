            (Encoding::SignedBig,32) => self.contiguous(bytes,out,channels,|src,dst| {
                for (slot,&word) in dst.iter_mut().zip(src.as_chunks::<4>().0) {
                    *slot = Sample::Signed(i32::from_be_bytes(word));
                }
            })?,
            (Encoding::SignedLittle,32) => self.contiguous(bytes,out,channels,|src,dst| {
                for (slot,&word) in dst.iter_mut().zip(src.as_chunks::<4>().0) {
                    *slot = Sample::Signed(i32::from_le_bytes(word));
                }
            })?,

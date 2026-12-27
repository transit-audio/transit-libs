            (Encoding::SignedBig,16) => self.contiguous(bytes,out,channels,|src,dst| {
                for (slot,&word) in dst.iter_mut().zip(src.as_chunks::<2>().0) {
                    *slot = Sample::Signed(i32::from(i16::from_be_bytes(word)));
                }
            })?,
            (Encoding::SignedLittle,16) => self.contiguous(bytes,out,channels,|src,dst| {
                for (slot,&word) in dst.iter_mut().zip(src.as_chunks::<2>().0) {
                    *slot = Sample::Signed(i32::from(i16::from_le_bytes(word)));
                }
            })?,

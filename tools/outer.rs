    pub fn read(&mut self, offset:u64, bytes:&[u8], eof:bool, out:&mut [Sample])
        -> core::result::Result<Progress,ReadError> {
        match (self.layout.encoding,self.layout.precision) {
            (Encoding::SignedBig | Encoding::SignedLittle,16 | 32) =>
                self.read_window::<true>(offset,bytes,eof,out),
            _ => self.read_window::<false>(offset,bytes,eof,out),
        }
    }

    #[inline(never)]
    fn read_window<const INTEGER_BLOCK:bool>(&mut self, offset:u64, bytes:&[u8], eof:bool, out:&mut [Sample])
        -> core::result::Result<Progress,ReadError> {

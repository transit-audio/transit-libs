            (Encoding::SignedBig | Encoding::SignedLittle, 16 | 32) =>
                self.integer_block(bytes, out, channels)?,

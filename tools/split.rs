        let remaining = if INTEGER_BLOCK {
            match (self.layout.encoding,self.layout.precision) {
                // Insert narrow16.rs and narrow32.rs here.
                _ => out,
            }
        } else {
            match (self.layout.encoding,self.layout.precision) {
                // Insert the original SignedBig 24 and Float32 32 arms here.
                _ => out,
            }
        };

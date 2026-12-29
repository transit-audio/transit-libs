#![no_std]
#![forbid(unsafe_code)]
#![doc = include_str!("../README.md")]

mod read;
mod table;

pub use read::{
    Frames, Interleaved, MAX_POSITION, MAX_RATE, Mono, Planar, ReadStatus, accepts, direct, halo, reach, read, read_frame, read_frame_with_status,
    taps,
};
pub use table::{BETA, I0_TERMS, PHASES, SincTable, TABLE_LEN, ZERO_CROSSINGS, bessel_i0, kernel};

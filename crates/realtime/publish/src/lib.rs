#![no_std]
#![forbid(unsafe_code)]
//! Fixed word publication. Only x86-64 and AArch64 with native 64-bit atomics.
#![doc = include_str!("../README.md")]

#[cfg(all(target_has_atomic = "64", any(target_arch = "x86_64", target_arch = "aarch64")))]
mod protocol;
#[cfg(all(target_has_atomic = "64", any(target_arch = "x86_64", target_arch = "aarch64")))]
use core::sync::atomic::AtomicU64 as Word;
#[cfg(all(target_has_atomic = "64", any(target_arch = "x86_64", target_arch = "aarch64")))]
pub use protocol::*;

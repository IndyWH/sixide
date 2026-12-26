//! Tells the processor to treat numbers too small to hear as zero.
//!
//! A filter that rings out would otherwise end in such numbers, which some processors compute very
//! slowly. The setting is put back when the guard is dropped.

#![allow(unsafe_code)]

pub struct NoDenormals(#[allow(dead_code)] u64);

#[cfg(target_arch = "x86_64")]
mod arch {
    use std::arch::asm;
    /// Flush to zero, and denormals are zero.
    pub const BITS: u64 = 0x8040;
    pub fn read() -> u64 {
        let mut v = 0u32;
        // SAFETY: stores the SSE control register in `v` and touches nothing else.
        unsafe { asm!("stmxcsr [{}]", in(reg) &mut v, options(nostack)) };
        v as u64
    }
    pub fn write(v: u64) {
        let v = v as u32;
        // SAFETY: `v` is a value read from this register with only the two denormal bits changed.
        unsafe { asm!("ldmxcsr [{}]", in(reg) &v, options(nostack)) };
    }
}

#[cfg(target_arch = "aarch64")]
mod arch {
    use std::arch::asm;
    /// Flush to zero.
    pub const BITS: u64 = 1 << 24;
    pub fn read() -> u64 {
        let v: u64;
        // SAFETY: reads the floating point control register.
        unsafe { asm!("mrs {}, fpcr", out(reg) v, options(nomem, nostack)) };
        v
    }
    pub fn write(v: u64) {
        // SAFETY: `v` is a value read from this register with only the flush bit changed.
        unsafe { asm!("msr fpcr, {}", in(reg) v, options(nomem, nostack)) };
    }
}

#[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
mod arch {
    pub const BITS: u64 = 0;
    pub fn read() -> u64 {
        0
    }
    pub fn write(_: u64) {}
}

impl NoDenormals {
    pub fn new() -> Self {
        let old = arch::read();
        arch::write(old | arch::BITS);
        Self(old)
    }
}

impl Drop for NoDenormals {
    fn drop(&mut self) {
        arch::write(self.0);
    }
}

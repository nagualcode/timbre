//! Flush-to-zero / denormals-are-zero guard for real-time audio processing.
//!
//! Prevents gradual CPU spikes on x86-64 and ensures consistent behavior on
//! aarch64 when recursive integrators, FFT frames, and erosion tails decay
//! toward subnormal floating-point values.

pub struct NoDenormals {
    #[cfg(target_arch = "x86_64")]
    prev_mxcsr: u32,
    #[cfg(target_arch = "aarch64")]
    prev_fpcr: u64,
}

impl NoDenormals {
    #[inline]
    pub fn new() -> Self {
        #[cfg(target_arch = "x86_64")]
        unsafe {
            let mut prev: u32 = 0;
            core::arch::asm!("stmxcsr [{}]", in(reg) &mut prev, options(nostack, preserves_flags));
            // FTZ (bit 15 = 0x8000) | DAZ (bit 6 = 0x0040)
            let next: u32 = prev | 0x8040;
            core::arch::asm!("ldmxcsr [{}]", in(reg) &next, options(nostack, preserves_flags));
            Self { prev_mxcsr: prev }
        }
        #[cfg(target_arch = "aarch64")]
        unsafe {
            let mut prev: u64;
            core::arch::asm!("mrs {}, fpcr", out(reg) prev, options(nomem, nostack));
            // FZ (bit 24 = 1 << 24)
            let next = prev | (1u64 << 24);
            core::arch::asm!("msr fpcr, {}", in(reg) next, options(nomem, nostack));
            Self { prev_fpcr: prev }
        }
        #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
        {
            Self {}
        }
    }
}

impl Default for NoDenormals {
    #[inline]
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for NoDenormals {
    #[inline]
    fn drop(&mut self) {
        #[cfg(target_arch = "x86_64")]
        unsafe {
            core::arch::asm!("ldmxcsr [{}]", in(reg) &self.prev_mxcsr, options(nostack, preserves_flags));
        }
        #[cfg(target_arch = "aarch64")]
        unsafe {
            core::arch::asm!("msr fpcr, {}", in(reg) self.prev_fpcr, options(nomem, nostack));
        }
    }
}

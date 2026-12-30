//! The only part that talks to Windows directly.

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetCurrentProcessId() -> u32;
}

/// The number Windows gave this program.
#[must_use]
pub fn own_id() -> u32 {
    // SAFETY: takes nothing, can't fail and only returns a number.
    unsafe { GetCurrentProcessId() }
}

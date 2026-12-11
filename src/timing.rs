use crate::{native::*, Gate};
use std::time::{Duration, Instant};

pub struct PreciseWaiter {
    Timer: isize,
}
impl PreciseWaiter {
    pub fn New() -> Result<Self, String> {
        unsafe {
            let Timer = CreateWaitableTimerExW(std::ptr::null(), std::ptr::null(), 2, 0x100002);
            if Timer == 0 {
                return Err(format!(
                    "Could not create the high-resolution click timer (Windows error {}).",
                    GetLastError()
                ));
            }
            Ok(Self { Timer })
        }
    }
    pub fn WaitUntil(&self, Gate: &Gate, Epoch: u64, Deadline: Instant) -> Result<bool, String> {
        if !Gate.Current(Epoch) {
            return Ok(false);
        }
        let Remaining = Deadline.saturating_duration_since(Instant::now());
        if Remaining.is_zero() {
            return Ok(Gate.Current(Epoch));
        }
        let Due =
            -((Remaining.as_nanos().saturating_add(99) / 100).min(i64::MAX as u128) as i64).max(1);
        unsafe {
            if SetWaitableTimerEx(
                self.Timer,
                &Due,
                0,
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                0,
            ) == 0
            {
                return Err(format!(
                    "Could not schedule a click (Windows error {}).",
                    GetLastError()
                ));
            }
            loop {
                if !Gate.Current(Epoch) {
                    return Ok(false);
                }
                match WaitForSingleObject(self.Timer, 10) {
                    0 => return Ok(Gate.Current(Epoch)),
                    258 => {}
                    _ => {
                        return Err(format!(
                            "Click timer wait failed (Windows error {}).",
                            GetLastError()
                        ))
                    }
                }
            }
        }
    }
}
impl Drop for PreciseWaiter {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.Timer);
        }
    }
}

pub fn NextDeadline(Previous: Instant, Now: Instant, Period: Duration) -> Instant {
    let Next = Previous + Period;
    // Do not emit a burst to catch up after suspension or a long scheduling stall.
    if Next <= Now {
        Now + Period
    } else {
        Next
    }
}

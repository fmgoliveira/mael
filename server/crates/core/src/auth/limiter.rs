//! Login throttling: at most 5 attempts per minute per IP, then exponential lockout.
//!
//! The limiter is keyed by client IP only. Keying lockouts by email would let anyone who knows
//! the owner's address lock the owner out.

use std::collections::{HashMap, VecDeque};
use std::net::IpAddr;
use std::sync::Mutex;

const WINDOW_MS: i64 = 60_000;
const MAX_PER_WINDOW: usize = 5;
const LOCKOUT_AFTER_FAILURES: u32 = 5;
const BASE_LOCKOUT_MS: i64 = 30_000;
const MAX_LOCKOUT_MS: i64 = 3_600_000;
const MAX_TRACKED: usize = 10_000;

#[derive(Default)]
struct IpState {
    attempts: VecDeque<i64>,
    failures: u32,
    locked_until: i64,
}

/// In-memory login limiter. State is lost on restart, which only ever loosens it briefly.
#[derive(Default)]
pub struct LoginLimiter {
    inner: Mutex<HashMap<IpAddr, IpState>>,
}

impl LoginLimiter {
    /// Creates an empty limiter.
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers an attempt. `Err(retry_after_secs)` when the caller must wait.
    pub fn check(&self, ip: IpAddr, now_ms: i64) -> Result<(), u32> {
        let mut map = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if map.len() > MAX_TRACKED {
            map.retain(|_, s| {
                s.locked_until > now_ms || s.attempts.back().is_some_and(|t| now_ms - t < WINDOW_MS)
            });
        }
        let st = map.entry(ip).or_default();
        if now_ms < st.locked_until {
            return Err(secs_ceil(st.locked_until - now_ms));
        }
        while st.attempts.front().is_some_and(|t| now_ms - t >= WINDOW_MS) {
            st.attempts.pop_front();
        }
        if st.attempts.len() >= MAX_PER_WINDOW {
            let wait = st
                .attempts
                .front()
                .map_or(WINDOW_MS, |t| t + WINDOW_MS - now_ms);
            return Err(secs_ceil(wait));
        }
        st.attempts.push_back(now_ms);
        Ok(())
    }

    /// Records a failed login; repeated failures lock the IP out for 30 s, 60 s, 120 s, ... up to 1 h.
    pub fn record_failure(&self, ip: IpAddr, now_ms: i64) {
        let mut map = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let st = map.entry(ip).or_default();
        st.failures += 1;
        if st.failures >= LOCKOUT_AFTER_FAILURES {
            let exp = (st.failures - LOCKOUT_AFTER_FAILURES).min(20);
            let lock = (BASE_LOCKOUT_MS << exp).min(MAX_LOCKOUT_MS);
            st.locked_until = now_ms + lock;
        }
    }

    /// Clears failure history after a successful login.
    pub fn record_success(&self, ip: IpAddr) {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&ip);
    }
}

fn secs_ceil(ms: i64) -> u32 {
    ((ms.max(0) + 999) / 1000) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    const IP: IpAddr = IpAddr::V4(std::net::Ipv4Addr::new(203, 0, 113, 1));

    #[test]
    fn sixth_attempt_in_a_minute_is_refused_then_window_slides() {
        let l = LoginLimiter::new();
        for i in 0..5 {
            assert!(l.check(IP, i * 1000).is_ok());
        }
        let wait = l.check(IP, 6_000).unwrap_err();
        assert_eq!(wait, 54);
        assert!(l.check(IP, 60_000).is_ok());
    }

    #[test]
    fn failures_lock_out_exponentially() {
        let l = LoginLimiter::new();
        let mut t = 0;
        for _ in 0..5 {
            l.check(IP, t).unwrap();
            l.record_failure(IP, t);
            t += 61_000; // keep the per-minute window out of the way
        }
        // 5th failure locks for 30 s.
        let t_fail = t - 61_000;
        assert_eq!(l.check(IP, t_fail + 1).unwrap_err(), 30);
        l.check(IP, t_fail + 30_000).unwrap();
        l.record_failure(IP, t_fail + 30_000);
        // 6th failure locks for 60 s.
        assert_eq!(l.check(IP, t_fail + 30_001).unwrap_err(), 60);
        l.record_success(IP);
        assert!(l.check(IP, t_fail + 30_002).is_ok());
    }

    #[test]
    fn other_ips_are_unaffected() {
        let l = LoginLimiter::new();
        for i in 0..5 {
            l.check(IP, i).unwrap();
        }
        assert!(l.check(IP, 10).is_err());
        assert!(l.check("198.51.100.7".parse().unwrap(), 10).is_ok());
    }
}

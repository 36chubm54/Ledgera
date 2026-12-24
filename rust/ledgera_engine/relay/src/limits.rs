//! In-memory request limits: a fixed window per key (client address, email,
//! device). A restart forgets them, which is fine for a small private relay.

use std::collections::HashMap;
use std::sync::Mutex;

pub struct RateLimiter {
    windows: Mutex<HashMap<String, (i64, u32)>>,
}

/// A rule: at most `max` requests per `window_s` seconds.
#[derive(Debug, Clone, Copy)]
pub struct Rule {
    pub max: u32,
    pub window_s: i64,
}

/// Code requests and code checks from one address.
pub const AUTH_PER_IP: Rule = Rule {
    max: 20,
    window_s: 10 * 60,
};
/// Codes mailed to one email. With the attempts each code allows this bounds
/// guessing (40 an hour), and it keeps the mailbox from being flooded. Wrong
/// codes are counted only against the sign-in they name: a limit per email
/// would let anyone who knows the address lock its owner out.
pub const CODES_PER_EMAIL: Rule = Rule {
    max: 8,
    window_s: 60 * 60,
};
/// The part of [`CODES_PER_EMAIL`] one address may use up.
pub const CODES_PER_EMAIL_AND_IP: Rule = Rule {
    max: 5,
    window_s: 60 * 60,
};
/// Everything a signed-in device does.
pub const PER_DEVICE: Rule = Rule {
    max: 600,
    window_s: 60,
};

impl Default for RateLimiter {
    fn default() -> Self {
        Self {
            windows: Mutex::new(HashMap::new()),
        }
    }
}

impl RateLimiter {
    /// Counts one request; `Err(seconds)` when the key is over its rule.
    pub fn check(&self, key: &str, rule: Rule, now: i64) -> Result<(), i64> {
        let mut windows = self.windows.lock().unwrap_or_else(|p| p.into_inner());
        if windows.len() > 100_000 {
            windows.retain(|_, (start, _)| now - *start < 60 * 60);
        }
        let entry = windows.entry(key.to_owned()).or_insert((now, 0));
        if now - entry.0 >= rule.window_s {
            *entry = (now, 0);
        }
        if entry.1 >= rule.max {
            return Err((entry.0 + rule.window_s - now).max(1));
        }
        entry.1 += 1;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_until_the_window_ends() {
        let limiter = RateLimiter::default();
        let rule = Rule {
            max: 2,
            window_s: 10,
        };
        assert!(limiter.check("k", rule, 0).is_ok());
        assert!(limiter.check("k", rule, 1).is_ok());
        assert_eq!(limiter.check("k", rule, 4), Err(6));
        assert!(limiter.check("other", rule, 4).is_ok());
        assert!(limiter.check("k", rule, 10).is_ok());
    }
}

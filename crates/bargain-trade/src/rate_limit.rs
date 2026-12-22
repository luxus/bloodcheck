//! Header-driven sliding-window rate limiter matching GGG `trade2` policies.

use std::collections::{HashMap, VecDeque};
use std::time::{Duration, Instant};

/// Single rule parsed from `X-Rate-Limit-{Rule}` (`max_hits:window_secs:penalty_secs`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RateRuleSpec {
    pub max_hits: u32,
    pub window_secs: u64,
    pub penalty_secs: u64,
}

/// Live server counter parsed from `X-Rate-Limit-{Rule}-State`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RateRuleState {
    pub current_hits: u32,
    pub window_secs: u64,
    pub active_penalty_secs: u64,
}

/// Parses matching `X-Rate-Limit-{Rule}` and `X-Rate-Limit-{Rule}-State` headers.
#[must_use]
pub fn parse_rate_limit_header(
    limit_header: &str,
    state_header: &str,
) -> Vec<(RateRuleSpec, RateRuleState)> {
    let limits = limit_header.split(',').filter_map(parse_triple);
    let states: Vec<(u32, u64, u64)> = state_header.split(',').filter_map(parse_triple).collect();

    limits
        .enumerate()
        .map(|(idx, (max_hits, window_secs, penalty_secs))| {
            let (current_hits, state_window, active_penalty_secs) =
                states.get(idx).copied().unwrap_or((0, window_secs, 0));
            (
                RateRuleSpec {
                    max_hits,
                    window_secs,
                    penalty_secs,
                },
                RateRuleState {
                    current_hits,
                    window_secs: state_window,
                    active_penalty_secs,
                },
            )
        })
        .collect()
}

fn parse_triple(raw: &str) -> Option<(u32, u64, u64)> {
    #[cfg(all(target_os = "linux", feature = "blood-engine"))]
    {
        parse_triple_blood(raw)
    }
    #[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
    {
        parse_triple_rust(raw)
    }
}

#[cfg(all(target_os = "linux", feature = "blood-engine"))]
fn parse_triple_blood(raw: &str) -> Option<(u32, u64, u64)> {
    unsafe extern "C" {
        fn bargain_blood_parse_rate_triple(
            raw_ptr: *const u8,
            raw_len: usize,
            out_triple_ptr: *mut u64,
            out_triple_len: usize,
        ) -> i32;
    }
    let bytes = raw.as_bytes();
    let mut out = [0u64; 3];
    // SAFETY: `bytes` is a valid immutable slice and `out` is an exclusively borrowed 3-element
    // stack buffer for the duration of this synchronous C call; neither pointer is retained.
    let ok = unsafe {
        bargain_blood_parse_rate_triple(bytes.as_ptr(), bytes.len(), out.as_mut_ptr(), out.len())
    };
    if ok != 1 {
        return None;
    }
    let max_hits = u32::try_from(out[0]).ok()?;
    Some((max_hits, out[1], out[2]))
}

#[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
fn parse_triple_rust(raw: &str) -> Option<(u32, u64, u64)> {
    let mut parts = raw.trim().split(':');
    let a = parts.next()?.trim().parse::<u32>().ok()?;
    let b = parts.next()?.trim().parse::<u64>().ok()?;
    let c = parts.next()?.trim().parse::<u64>().ok()?;
    Some((a, b, c))
}

#[derive(Clone, Debug)]
struct RuleBucket {
    spec: RateRuleSpec,
    timestamps: VecDeque<Instant>,
}

#[derive(Clone, Debug, Default)]
struct PolicyState {
    buckets: Vec<RuleBucket>,
    blocked_until: Option<Instant>,
}

/// Tracks per-policy request budgets strictly from GGG response headers.
#[derive(Clone, Debug, Default)]
pub struct RateLimiter {
    policies: HashMap<String, PolicyState>,
}

impl RateLimiter {
    /// Creates an empty rate limiter.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns how long a caller must wait before sending another request under `policy`.
    #[must_use]
    pub fn wait_duration(&mut self, policy: &str, now: Instant) -> Duration {
        let Some(state) = self.policies.get_mut(policy) else {
            return Duration::ZERO;
        };

        let mut wait = Duration::ZERO;
        if let Some(until) = state.blocked_until
            && until > now
        {
            wait = wait.max(until.duration_since(now));
        }

        for bucket in &mut state.buckets {
            let window = Duration::from_secs(bucket.spec.window_secs);
            prune_expired(&mut bucket.timestamps, window, now);
            let max_hits = usize::try_from(bucket.spec.max_hits).unwrap_or(usize::MAX);
            if max_hits > 0
                && bucket.timestamps.len() >= max_hits
                && let Some(oldest) = bucket.timestamps.get(bucket.timestamps.len() - max_hits)
            {
                let release_at = *oldest + window;
                if release_at > now {
                    wait = wait.max(release_at.duration_since(now));
                }
            }
        }

        wait
    }

    /// Records a single outgoing request against every active rule in `policy`.
    pub fn record_request(&mut self, policy: &str, now: Instant) {
        let state = self.policies.entry(policy.to_owned()).or_default();
        for bucket in &mut state.buckets {
            let window = Duration::from_secs(bucket.spec.window_secs);
            prune_expired(&mut bucket.timestamps, window, now);
            bucket.timestamps.push_back(now);
        }
    }

    /// Records an HTTP `429 Too Many Requests` penalty deadline.
    pub fn record_429(&mut self, policy: &str, retry_after_secs: u64, now: Instant) {
        let state = self.policies.entry(policy.to_owned()).or_default();
        let until = now + Duration::from_secs(retry_after_secs.max(1));
        state.blocked_until = Some(state.blocked_until.map_or(until, |prev| prev.max(until)));
    }

    /// Synchronises rule definitions and server-observed counters from HTTP headers.
    pub fn update_from_headers(
        &mut self,
        fallback_policy: &str,
        headers: &[(String, String)],
        now: Instant,
    ) {
        let policy = header_value(headers, "x-rate-limit-policy").unwrap_or(fallback_policy);
        let Some(rules_csv) = header_value(headers, "x-rate-limit-rules") else {
            return;
        };

        let mut parsed_rules = Vec::new();
        for rule_name in rules_csv
            .split(',')
            .map(str::trim)
            .filter(|r| !r.is_empty())
        {
            let limit_key = format!("x-rate-limit-{}", rule_name.to_ascii_lowercase());
            let state_key = format!("{limit_key}-state");
            if let (Some(limit_val), Some(state_val)) = (
                header_value(headers, &limit_key),
                header_value(headers, &state_key),
            ) {
                parsed_rules.extend(parse_rate_limit_header(limit_val, state_val));
            }
        }

        if parsed_rules.is_empty() {
            return;
        }

        let state = self.policies.entry(policy.to_owned()).or_default();
        let mut next_buckets = Vec::with_capacity(parsed_rules.len());

        for (spec, server_state) in parsed_rules {
            if server_state.active_penalty_secs > 0 {
                let until = now + Duration::from_secs(server_state.active_penalty_secs);
                state.blocked_until =
                    Some(state.blocked_until.map_or(until, |prev| prev.max(until)));
            }

            let window = Duration::from_secs(spec.window_secs);
            let mut timestamps = state
                .buckets
                .iter()
                .find(|b| b.spec == spec)
                .map_or_default(|b| b.timestamps.clone());
            prune_expired(&mut timestamps, window, now);

            let server_hits = usize::try_from(server_state.current_hits).unwrap_or(0);
            while timestamps.len() < server_hits {
                timestamps.push_back(now);
            }

            next_buckets.push(RuleBucket { spec, timestamps });
        }

        state.buckets = next_buckets;
    }
}

fn header_value<'a>(headers: &'a [(String, String)], lower_key: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(lower_key))
        .map(|(_, v)| v.as_str())
}

fn prune_expired(timestamps: &mut VecDeque<Instant>, window: Duration, now: Instant) {
    while let Some(front) = timestamps.front() {
        if now.saturating_duration_since(*front) >= window {
            let _ = timestamps.pop_front();
        } else {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_multi_rule_ggg_headers_and_computes_wait() {
        let parsed = parse_rate_limit_header("5:10:60,15:60:120", "5:10:0,6:60:0");
        assert_eq!(parsed.len(), 2);
        assert_eq!(
            parsed[0].0,
            RateRuleSpec {
                max_hits: 5,
                window_secs: 10,
                penalty_secs: 60,
            }
        );
        assert_eq!(parsed[0].1.current_hits, 5);
        assert_eq!(parsed[1].1.current_hits, 6);

        let mut limiter = RateLimiter::new();
        let t0 = Instant::now();
        let headers = vec![
            (
                "X-Rate-Limit-Policy".into(),
                "trade-search-request-limit".into(),
            ),
            ("X-Rate-Limit-Rules".into(), "Ip".into()),
            ("X-Rate-Limit-Ip".into(), "2:10:60".into()),
            ("X-Rate-Limit-Ip-State".into(), "2:10:0".into()),
        ];
        limiter.update_from_headers("search", &headers, t0);

        let wait = limiter.wait_duration("trade-search-request-limit", t0 + Duration::from_secs(3));
        assert_eq!(wait, Duration::from_secs(7));
        assert_eq!(
            limiter.wait_duration("trade-search-request-limit", t0 + Duration::from_secs(11)),
            Duration::ZERO
        );
    }

    #[test]
    fn honors_429_retry_after_and_active_penalty() {
        let mut limiter = RateLimiter::new();
        let t0 = Instant::now();
        limiter.record_429("search", 30, t0);
        assert_eq!(
            limiter.wait_duration("search", t0 + Duration::from_secs(5)),
            Duration::from_secs(25)
        );
        assert_eq!(
            limiter.wait_duration("search", t0 + Duration::from_secs(31)),
            Duration::ZERO
        );
    }

    #[test]
    fn waits_for_excess_hits_when_bucket_exceeds_max_hits() {
        let mut limiter = RateLimiter::new();
        let t0 = Instant::now();
        let headers = vec![
            ("X-Rate-Limit-Policy".into(), "search".into()),
            ("X-Rate-Limit-Rules".into(), "Ip".into()),
            ("X-Rate-Limit-Ip".into(), "1:10:60".into()),
            ("X-Rate-Limit-Ip-State".into(), "1:10:0".into()),
        ];
        limiter.update_from_headers("search", &headers, t0);

        let t1 = t0 + Duration::from_secs(4);
        let over_headers = vec![
            ("X-Rate-Limit-Policy".into(), "search".into()),
            ("X-Rate-Limit-Rules".into(), "Ip".into()),
            ("X-Rate-Limit-Ip".into(), "1:10:60".into()),
            ("X-Rate-Limit-Ip-State".into(), "2:10:0".into()),
        ];
        limiter.update_from_headers("search", &over_headers, t1);

        let wait = limiter.wait_duration("search", t1);
        assert_eq!(wait, Duration::from_secs(10));
        assert_eq!(limiter.wait_duration("search", t1 + wait), Duration::ZERO);
    }

    #[cfg(all(target_os = "linux", feature = "blood-engine"))]
    #[test]
    fn blood_rate_wait_matches_sliding_window_contract() {
        unsafe extern "C" {
            fn bargain_blood_rate_wait_ms(
                max_hits: u32,
                window_ms: u64,
                blocked_until_ms: u64,
                timestamps_ptr: *const u64,
                timestamps_len: usize,
                now_ms: u64,
            ) -> u64;
        }
        let ts = [0u64, 500u64];
        // SAFETY: `ts` is a valid immutable slice for the duration of this synchronous call.
        let wait = unsafe { bargain_blood_rate_wait_ms(1, 1000, 0, ts.as_ptr(), ts.len(), 500) };
        assert_eq!(wait, 1000);
        // SAFETY: `ts` is a valid immutable slice for the duration of this synchronous call.
        let after =
            unsafe { bargain_blood_rate_wait_ms(1, 1000, 0, ts.as_ptr(), ts.len(), 500 + wait) };
        assert_eq!(after, 0);
    }
}

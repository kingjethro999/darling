//! Proactive heads-ups: Darling watches the machine and speaks up before trouble, the way
//! JARVIS would ("Battery's at 12 percent — you'll want the charger"). Each alert has a
//! threshold, a hysteresis band so it doesn't flap, and a cooldown so it never nags.

use crate::sys::Stats;
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct Watch {
    battery_low: Option<Instant>,
    battery_critical: Option<Instant>,
    battery_fast_drain: Option<Instant>,
    battery_samples: Vec<(Instant, u32)>,
    battery_full_notified: bool,
    battery_saw_under_80: bool,
    disk_warn: Option<Instant>,
    disk: Option<Instant>,
    ram: Option<Instant>,
    ram_high_checks: u32,
    cpu: Option<Instant>,
    cpu_high_checks: u32,
}

fn due(last: Option<Instant>, now: Instant, cooldown: Duration) -> bool {
    last.is_none_or(|t| now.duration_since(t) >= cooldown)
}

impl Watch {
    /// Call about once a minute. Returns sentences worth saying now.
    pub fn check(&mut self, s: &Stats, now: Instant) -> Vec<String> {
        let mut out = vec![];
        if let Some(b) = &s.battery {
            let draining = b.status.eq_ignore_ascii_case("discharging");
            if !draining {
                // Plugged in: re-arm discharge alerts and clear drain history.
                self.battery_low = None;
                self.battery_critical = None;
                self.battery_samples.clear();
                if b.percent >= 99 && self.battery_saw_under_80 && !self.battery_full_notified {
                    self.battery_full_notified = true;
                    self.battery_saw_under_80 = false;
                    out.push("Battery is fully charged. You can unplug whenever you like.".into());
                }
            } else {
                self.battery_full_notified = false;
                if b.percent < 80 {
                    self.battery_saw_under_80 = true;
                }
                self.battery_samples.push((now, b.percent));
                self.battery_samples
                    .retain(|(t, _)| now.duration_since(*t) <= Duration::from_secs(10 * 60));
                if b.percent <= 7 && due(self.battery_critical, now, Duration::from_secs(10 * 60)) {
                    self.battery_critical = Some(now);
                    self.battery_low = Some(now);
                    out.push(format!(
                        "Battery is at {} percent. Plug in soon or save your work.",
                        b.percent
                    ));
                } else if b.percent <= 15 && self.battery_low.is_none() {
                    self.battery_low = Some(now);
                    out.push(format!(
                        "Heads up, battery is down to {} percent. You'll want the charger.",
                        b.percent
                    ));
                } else if b.percent > 15
                    && let Some(&(_, oldest_pct)) = self.battery_samples.first()
                    && oldest_pct >= b.percent.saturating_add(10)
                    && due(self.battery_fast_drain, now, Duration::from_secs(30 * 60))
                {
                    self.battery_fast_drain = Some(now);
                    out.push(format!(
                        "Battery dropped {} percent in the last few minutes. Want me to check what's using power?",
                        oldest_pct - b.percent
                    ));
                }
            }
        }
        if s.disk >= 95.0 && due(self.disk, now, Duration::from_secs(6 * 3600)) {
            self.disk = Some(now);
            self.disk_warn = Some(now);
            out.push(format!(
                "Your disk is {:.0} percent full, only {:.1} gigabytes left. Want me to find what's taking the space?",
                s.disk, s.disk_free_gb
            ));
        } else if s.disk >= 90.0 && due(self.disk_warn, now, Duration::from_secs(12 * 3600)) {
            self.disk_warn = Some(now);
            out.push(format!(
                "Heads up, your disk is {:.0} percent full ({:.1} gigabytes free).",
                s.disk, s.disk_free_gb
            ));
        }
        // RAM and CPU must stay high for several checks in a row.
        self.ram_high_checks = if s.ram >= 92.0 {
            self.ram_high_checks + 1
        } else {
            0
        };
        if self.ram_high_checks >= 3 && due(self.ram, now, Duration::from_secs(30 * 60)) {
            self.ram = Some(now);
            out.push(format!(
                "Memory has been about {:.0} percent full for a few minutes. Shall I show you what's using it?",
                s.ram
            ));
        }
        self.cpu_high_checks = if s.cpu >= 95.0 {
            self.cpu_high_checks + 1
        } else {
            0
        };
        if self.cpu_high_checks >= 5 && due(self.cpu, now, Duration::from_secs(30 * 60)) {
            self.cpu = Some(now);
            out.push(
                "The processor has been flat out for five minutes. Want me to check what's running hot?"
                    .into(),
            );
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sys::Battery;

    fn stats(battery: Option<(u32, &str)>, disk: f32, ram: f32) -> Stats {
        Stats {
            battery: battery.map(|(percent, status)| Battery {
                percent,
                status: status.into(),
            }),
            disk,
            disk_free_gb: 4.2,
            ram,
            ..Stats::default()
        }
    }

    #[test]
    fn battery_warns_once_then_again_when_critical_and_rearms_on_charge() {
        let mut w = Watch::default();
        let t = Instant::now();
        assert!(
            w.check(&stats(Some((40, "Discharging")), 50.0, 40.0), t)
                .is_empty()
        );
        assert_eq!(
            w.check(&stats(Some((14, "Discharging")), 50.0, 40.0), t)
                .len(),
            1
        );
        assert!(
            w.check(
                &stats(Some((12, "Discharging")), 50.0, 40.0),
                t + Duration::from_secs(60)
            )
            .is_empty()
        );
        assert!(
            w.check(
                &stats(Some((6, "Discharging")), 50.0, 40.0),
                t + Duration::from_secs(120)
            )[0]
            .contains("6 percent")
        );
        assert!(
            w.check(&stats(Some((20, "Charging")), 50.0, 40.0), t)
                .is_empty()
        );
        assert_eq!(
            w.check(&stats(Some((14, "Discharging")), 50.0, 40.0), t)
                .len(),
            1
        );
    }

    #[test]
    fn fast_drain_full_charge_and_disk_tiers() {
        let mut w = Watch::default();
        let t = Instant::now();
        assert!(
            w.check(&stats(Some((75, "Discharging")), 50.0, 40.0), t)
                .is_empty()
        );
        let drain = w.check(
            &stats(Some((62, "Discharging")), 50.0, 40.0),
            t + Duration::from_secs(300),
        );
        assert!(drain.iter().any(|m| m.contains("dropped 13 percent")));
        let full = w.check(
            &stats(Some((100, "Full")), 50.0, 40.0),
            t + Duration::from_secs(600),
        );
        assert!(full.iter().any(|m| m.contains("fully charged")));
        assert!(
            w.check(
                &stats(Some((100, "Full")), 50.0, 40.0),
                t + Duration::from_secs(660)
            )
            .is_empty()
        );
        let d90 = w.check(&stats(None, 91.0, 40.0), t);
        assert!(d90.iter().any(|m| m.contains("91 percent full")));
        assert!(
            w.check(&stats(None, 91.0, 40.0), t + Duration::from_secs(3600))
                .is_empty()
        );
        let d95 = w.check(&stats(None, 96.0, 40.0), t + Duration::from_secs(3600));
        assert!(d95.iter().any(|m| m.contains("96 percent full")));
    }

    #[test]
    fn disk_has_a_long_cooldown_and_ram_needs_persistence() {
        let mut w = Watch::default();
        let t = Instant::now();
        assert_eq!(w.check(&stats(None, 97.0, 40.0), t).len(), 1);
        assert!(
            w.check(&stats(None, 97.0, 40.0), t + Duration::from_secs(3600))
                .is_empty()
        );
        let mut w = Watch::default();
        assert!(w.check(&stats(None, 50.0, 95.0), t).is_empty());
        assert!(w.check(&stats(None, 50.0, 95.0), t).is_empty());
        assert_eq!(w.check(&stats(None, 50.0, 95.0), t).len(), 1);
        assert!(w.check(&stats(None, 50.0, 95.0), t).is_empty()); // cooldown
    }
}

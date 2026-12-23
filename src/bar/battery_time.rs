use std::{
    collections::VecDeque,
    fmt,
    time::{Duration, Instant},
};

use crate::battery::Reading;

// The Viper V3 Pro Master Guide gives about four hours from empty.
const VIPER_SECONDS_PER_POINT: u64 = 4 * 60 * 60 / 100;
const MAX_STEPS: usize = 5;
const POLL_GAP: Duration = Duration::from_secs(60);
const CHARGE_STALL: Duration = Duration::from_secs(15 * 60);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Estimate {
    ReportedCharge(u64),
    ReportedRuntime(u64),
    MeasuredRuntime(u64),
    TypicalCharge(u64),
    MeasuredCharge(u64),
}

impl fmt::Display for Estimate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (minutes, description) = match *self {
            Self::ReportedCharge(m) => (m, "to full"),
            Self::TypicalCharge(m) => (m, "to full on a 4 h cycle"),
            Self::MeasuredCharge(m) => (m, "to full at this rate"),
            Self::ReportedRuntime(m) => (m, "left"),
            Self::MeasuredRuntime(m) => (m, "left at this rate"),
        };
        match (minutes / 60, minutes % 60) {
            (0, m) => write!(f, "~{m} min {description}"),
            (h, 0) => write!(f, "~{h} h {description}"),
            (h, m) => write!(f, "~{h} h {m} min {description}"),
        }
    }
}

#[derive(Default)]
pub(super) struct BatteryTime {
    model: String,
    device_id: String,
    charging: Option<bool>,
    last_poll: Option<(u8, Instant)>,
    last_step: u8,
    changes: VecDeque<(u8, Instant)>,
}

impl BatteryTime {
    pub(super) fn estimate(&mut self, reading: Option<&Reading>, now: Instant) -> Option<Estimate> {
        let Some(reading) = reading.filter(|r| r.percent <= 100) else {
            *self = Self::default();
            return None;
        };
        if self.device_id != reading.device_id
            || self.model != reading.model
            || self.charging != reading.charging
        {
            self.device_id.clone_from(&reading.device_id);
            self.model.clone_from(&reading.model);
            self.charging = reading.charging;
            self.reset();
        }

        // Use increasing progress for both directions. A percentage-only
        // device can establish discharge through sustained decreases.
        let charging = reading.charging == Some(true);
        let progress = if charging {
            reading.percent
        } else {
            100 - reading.percent
        };
        if progress == 100 {
            self.reset();
            return None;
        }
        self.observe(progress, now);

        let reported = match reading.charging {
            Some(true) => reading.minutes_to_full.map(Estimate::ReportedCharge),
            Some(false) => reading.minutes_to_empty.map(Estimate::ReportedRuntime),
            None => None,
        };
        if reported.is_some() {
            return reported;
        }
        let remaining = 100 - progress;
        if let Some(pace) = self.measured_pace() {
            let minutes = rounded_minutes((pace * u32::from(remaining)).as_secs());
            return Some(if charging {
                Estimate::MeasuredCharge(minutes)
            } else {
                Estimate::MeasuredRuntime(minutes)
            });
        }
        (charging && reading.model == "Razer Viper V3 Pro").then(|| {
            Estimate::TypicalCharge(rounded_minutes(
                u64::from(remaining) * VIPER_SECONDS_PER_POINT,
            ))
        })
    }

    fn reset(&mut self) {
        self.last_poll = None;
        self.last_step = 0;
        self.changes.clear();
    }

    fn observe(&mut self, progress: u8, now: Instant) {
        if let Some((previous, when)) = self.last_poll {
            let step = progress.saturating_sub(previous);
            // Discharging by even one point can take hours or days. Once a
            // rate is known, retire it after three missed intervals.
            let stalled = self.changes.back().is_some_and(|&(_, t)| {
                let elapsed = now.duration_since(t);
                let points = u32::from(self.last_step);
                if self.charging == Some(true) {
                    elapsed > CHARGE_STALL * points
                } else {
                    self.measured_pace()
                        .is_some_and(|pace| elapsed > pace * points * 3)
                }
            });
            if now.duration_since(when) > POLL_GAP || progress < previous || stalled {
                self.reset();
            } else if step > 0 {
                // Keep ordinary rounding differences. A large change in step
                // size can indicate a recalibration or a different scale.
                if self.last_step.abs_diff(step) > 2 {
                    self.changes.clear();
                }
                self.last_step = step;
                // The initial reading could be partway through a step.
                self.changes.push_back((progress, now));
                if self.changes.len() > MAX_STEPS + 1 {
                    self.changes.pop_front();
                }
            }
        }
        self.last_poll = Some((progress, now));
    }

    fn measured_pace(&self) -> Option<Duration> {
        let &(first, start) = self.changes.front()?;
        let &(last, end) = self.changes.back()?;
        let span = end.duration_since(start);
        // Wait for two complete intervals and ignore bursts of updates.
        if self.changes.len() < 3 || span < Duration::from_secs(60) {
            return None;
        }
        Some(span / u32::from(last - first))
    }
}

fn rounded_minutes(seconds: u64) -> u64 {
    // Avoid implying minute-level precision for long estimates.
    let step = if seconds >= 30 * 60 { 5 } else { 1 };
    ((seconds + 30 * step) / (60 * step)).max(1) * step
}

#[cfg(test)]
mod tests {
    use super::*;
    use Estimate::{MeasuredCharge, MeasuredRuntime, TypicalCharge};

    fn viper(percent: u8) -> Reading {
        Reading {
            model: "Razer Viper V3 Pro".into(),
            percent,
            charging: Some(true),
            ..Reading::default()
        }
    }

    #[test]
    fn runtime_uses_falling_readings_on_every_model_including_percentage_only_mice() {
        let now = Instant::now();
        for (_, _, model) in crate::battery::usb_devices() {
            for charging in [Some(false), None] {
                let mut timer = BatteryTime::default();
                let mut sample = |percent, secs| {
                    let mouse = Reading {
                        model: model.into(),
                        percent,
                        charging,
                        ..Reading::default()
                    };
                    timer.estimate(Some(&mouse), now + Duration::from_secs(secs))
                };
                assert_eq!(sample(63, 0), None);
                assert_eq!(sample(62, 5), None);
                assert_eq!(sample(61, 65), None);
                assert_eq!(sample(60, 125), Some(MeasuredRuntime(60)), "{model}");
                assert_eq!(sample(61, 130), None);
            }
        }
    }

    #[test]
    fn runtime_handles_hours_between_drops_and_large_steps() {
        let mut timer = BatteryTime::default();
        let start = Instant::now();
        for step in [1, 5, 10, 25] {
            let mut mouse = Reading {
                percent: 100,
                charging: Some(false),
                ..Reading::default()
            };
            // Three complete hours with one poll per minute.
            for minute in 0..=180 {
                mouse.percent = 100 - (minute / 60) as u8 * step;
                let estimate =
                    timer.estimate(Some(&mouse), start + Duration::from_secs(minute * 60));
                if minute == 180 {
                    assert_eq!(
                        estimate,
                        Some(MeasuredRuntime(
                            u64::from(mouse.percent) * 60 / u64::from(step)
                        ))
                    );
                } else {
                    assert_eq!(estimate, None);
                }
            }
            timer.estimate(None, start + Duration::from_secs(10805));
        }
    }

    #[test]
    fn runtime_expires_on_stalls_or_poll_interruptions() {
        let start = Instant::now();
        for gap in [false, true] {
            let mut timer = BatteryTime::default();
            let mut sample = |percent, secs| {
                let reading = Reading {
                    percent,
                    ..Reading::default()
                };
                timer.estimate(Some(&reading), start + Duration::from_secs(secs))
            };
            for i in 0..=3 {
                sample(53 - i, u64::from(i) * 60);
            }
            assert_eq!(sample(50, 240), Some(MeasuredRuntime(50)));
            if gap {
                assert_eq!(sample(49, 301), None);
            } else {
                sample(50, 300);
                assert_eq!(sample(50, 360), Some(MeasuredRuntime(50)));
                assert_eq!(sample(50, 365), None);
            }
        }
    }

    #[test]
    fn runtime_and_charge_estimates_never_cross_sessions_or_endpoints() {
        let now = Instant::now();
        let mut timer = BatteryTime::default();
        let mut mouse = Reading {
            charging: Some(false),
            ..viper(70)
        };
        for i in 0..=3 {
            mouse.percent = 70 - i;
            timer.estimate(Some(&mouse), now + Duration::from_secs(u64::from(i) * 60));
        }
        let now = now + Duration::from_secs(185);
        assert_eq!(timer.estimate(Some(&mouse), now), Some(MeasuredRuntime(65)));
        mouse.minutes_to_empty = Some(37);
        assert_eq!(
            timer.estimate(Some(&mouse), now),
            Some(Estimate::ReportedRuntime(37))
        );
        mouse.charging = Some(true);
        assert_eq!(timer.estimate(Some(&mouse), now), Some(TypicalCharge(80)));
        mouse.charging = None;
        assert_eq!(timer.estimate(Some(&mouse), now), None);
        mouse.charging = Some(false);
        for percent in [0, 101, 255] {
            mouse.percent = percent;
            assert_eq!(timer.estimate(Some(&mouse), now), None);
        }
    }

    #[test]
    fn only_the_viper_has_a_nominal_estimate_while_charging_below_full() {
        let mut timer = BatteryTime::default();
        let now = Instant::now();
        assert_eq!(
            timer.estimate(Some(&viper(30)), now),
            Some(TypicalCharge(170))
        );
        assert_eq!(
            timer.estimate(Some(&viper(99)), now),
            Some(TypicalCharge(2))
        );
        assert_eq!(timer.estimate(Some(&viper(100)), now), None);
        for charging in [None, Some(false)] {
            let idle = Reading {
                charging,
                ..viper(30)
            };
            assert_eq!(timer.estimate(Some(&idle), now), None);
        }
        let other = Reading {
            model: "Razer Viper V3 Pro SE".into(),
            ..viper(30)
        };
        assert_eq!(timer.estimate(Some(&other), now), None);
    }

    #[test]
    fn measured_estimates_work_for_any_model_that_reports_charging_progress() {
        let start = Instant::now();
        for (_, _, model) in crate::battery::usb_devices() {
            let mut timer = BatteryTime::default();
            let mut sample = |i: u8| {
                let reading = Reading {
                    model: model.into(),
                    percent: 47 + i,
                    charging: Some(true),
                    ..Reading::default()
                };
                timer.estimate(
                    Some(&reading),
                    start + Duration::from_secs(u64::from(i) * 60),
                )
            };
            if model != "Razer Viper V3 Pro" {
                assert_eq!(sample(0), None, "{model}");
            } else {
                assert_eq!(sample(0), Some(TypicalCharge(125)));
            }
            sample(1);
            sample(2);
            assert_eq!(sample(3), Some(MeasuredCharge(50)), "{model}");
        }
    }

    #[test]
    fn measures_elapsed_time_per_percentage_point_on_coarse_scales() {
        let start = Instant::now();
        for step in [5, 10, 25] {
            let mut timer = BatteryTime::default();
            let mut estimate = None;
            // One percentage point per minute, with long plateaus.
            for minute in 0..=3 * step {
                let reading = Reading {
                    model: "Coarse battery".into(),
                    percent: minute / step * step,
                    charging: Some(true),
                    ..Reading::default()
                };
                let now = start + Duration::from_secs(u64::from(minute) * 60);
                estimate = timer.estimate(Some(&reading), now);
            }
            assert_eq!(estimate, Some(MeasuredCharge(u64::from(100 - 3 * step))));
        }
    }

    #[test]
    fn prefers_reported_time_and_never_carries_progress_to_another_mouse() {
        let start = Instant::now();
        for same_model in [false, true] {
            let mut timer = BatteryTime::default();
            let mut reading = Reading {
                model: "Mouse A".into(),
                device_id: "/dev/hidraw1".into(),
                charging: Some(true),
                ..Reading::default()
            };
            for i in 0..=3 {
                reading.percent = 30 + i;
                timer.estimate(
                    Some(&reading),
                    start + Duration::from_secs(u64::from(i) * 60),
                );
            }
            let now = start + Duration::from_secs(185);
            assert_eq!(
                timer.estimate(Some(&reading), now),
                Some(MeasuredCharge(65))
            );
            reading.minutes_to_full = Some(42);
            assert_eq!(
                timer.estimate(Some(&reading), now),
                Some(Estimate::ReportedCharge(42))
            );
            reading.minutes_to_full = None;
            if same_model {
                reading.device_id = "/dev/hidraw2".into();
            } else {
                reading.model = "Mouse B".into();
            }
            assert_eq!(timer.estimate(Some(&reading), now), None);
            reading.minutes_to_full = Some(42);
            reading.charging = None;
            assert_eq!(timer.estimate(Some(&reading), now), None);
        }
    }

    #[test]
    fn times_complete_steps_and_adapts_to_recent_progress() {
        let mut timer = BatteryTime::default();
        let start = Instant::now();
        let mut sample = |percent, secs| {
            timer.estimate(Some(&viper(percent)), start + Duration::from_secs(secs))
        };
        assert_eq!(sample(27, 0), Some(TypicalCharge(175)));
        sample(28, 5);
        sample(28, 50);
        assert_eq!(sample(29, 65), Some(TypicalCharge(170)));
        assert_eq!(sample(30, 125), Some(MeasuredCharge(70)));
        assert_eq!(sample(30, 130), Some(MeasuredCharge(70)));
        // Five slower steps fully replace the initial one-minute pace.
        for i in 1..=5 {
            sample(29 + i, 65 + u64::from(i) * 120);
            sample(30 + i, 125 + u64::from(i) * 120);
        }
        assert_eq!(sample(35, 730), Some(MeasuredCharge(130)));
    }

    #[test]
    fn interrupted_or_discontinuous_samples_forget_the_previous_rate() {
        let now = Instant::now();
        for interruption in [
            None,
            Some(viper(25)),
            Some(viper(36)),
            Some(Reading {
                charging: Some(false),
                ..viper(30)
            }),
        ] {
            let mut timer = BatteryTime::default();
            for i in 0..=3 {
                timer.estimate(
                    Some(&viper(27 + i)),
                    now + Duration::from_secs(u64::from(i) * 60),
                );
            }
            assert_eq!(timer.measured_pace(), Some(Duration::from_secs(60)));
            timer.estimate(interruption.as_ref(), now + Duration::from_secs(185));
            assert_eq!(timer.measured_pace(), None);
        }
    }

    #[test]
    fn rejects_bursts_and_forgets_a_pace_after_a_gap_or_stall() {
        let start = Instant::now();
        for pause in [true, false] {
            let mut timer = BatteryTime::default();
            let mut sample = |percent, secs| {
                timer.estimate(Some(&viper(percent)), start + Duration::from_secs(secs))
            };
            sample(27, 0);
            sample(28, 5);
            sample(29, 10);
            assert_eq!(sample(30, 15), Some(TypicalCharge(170)));
            assert!(matches!(sample(31, 75), Some(MeasuredCharge(_))));
            if !pause {
                // Keep polling, but with no further progress.
                for secs in (135..=975).step_by(60) {
                    sample(31, secs);
                }
            }
            assert_eq!(sample(31, 980), Some(TypicalCharge(165)));
        }
    }

    #[test]
    fn displays_whole_hours_and_short_estimates_without_zero_units() {
        assert_eq!(
            TypicalCharge(170).to_string(),
            "~2 h 50 min to full on a 4 h cycle"
        );
        assert_eq!(MeasuredCharge(60).to_string(), "~1 h to full at this rate");
        assert_eq!(
            MeasuredCharge(12).to_string(),
            "~12 min to full at this rate"
        );
    }
}

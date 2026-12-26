//! Kernel interface byte counters sampled over a monotonic interval.
use std::{
    collections::BTreeMap,
    fs,
    time::{Duration, Instant},
};

type Counters = (u64, u64);

fn interfaces(dev: &str) -> BTreeMap<&str, Counters> {
    dev.lines()
        .filter_map(|line| {
            let (name, fields) = line.rsplit_once(':')?;
            let mut fields = fields.split_whitespace();
            let rx = fields.next()?.parse().ok()?;
            let tx = fields.nth(7)?.parse().ok()?;
            Some((name.trim(), (rx, tx)))
        })
        .collect()
}

fn selected<'a>(dev: &'a str, v4: &str, v6: &str) -> Option<(&'a str, Counters)> {
    let devices = interfaces(dev);
    let available = |name: &str| name != "lo" && devices.contains_key(name);
    let up = |flags: u32| flags & 1 != 0 && flags & 0x200 == 0;
    let ipv4 = v4
        .lines()
        .filter_map(|row| {
            let mut fields = row.split_whitespace();
            let name = fields.next()?;
            if !available(name) || fields.next()? != "00000000" {
                return None;
            }
            fields.next()?; // gateway
            if !up(u32::from_str_radix(fields.next()?, 16).ok()?) {
                return None;
            }
            let metric = fields.nth(2)?.parse::<u32>().ok()?;
            (fields.next()? == "00000000").then_some((metric, name))
        })
        .min();
    let ipv6 = || {
        v6.lines()
            .filter_map(|row| {
                let mut fields = row.split_whitespace();
                if fields.next()? != "00000000000000000000000000000000" || fields.next()? != "00" {
                    return None;
                }
                let metric = u32::from_str_radix(fields.nth(3)?, 16).ok()?;
                let flags = u32::from_str_radix(fields.nth(2)?, 16).ok()?;
                let name = fields.next()?;
                (available(name) && up(flags)).then_some((metric, name))
            })
            .min()
    };
    let name = ipv4
        .or_else(ipv6)
        .map(|(_, name)| name)
        .or_else(|| devices.keys().copied().find(|name| *name != "lo"))
        .or_else(|| devices.get_key_value("lo").map(|(&name, _)| name))?;
    devices
        .get_key_value(name)
        .map(|(&name, &counts)| (name, counts))
}

#[derive(Default)]
pub(crate) struct NetworkSampler {
    previous: Option<(String, Counters, Instant)>,
}

impl NetworkSampler {
    pub fn sample(&mut self) -> (Option<String>, Option<(f64, f64)>) {
        let dev = fs::read_to_string("/proc/net/dev").unwrap_or_default();
        let v4 = fs::read_to_string("/proc/net/route").unwrap_or_default();
        let v6 = fs::read_to_string("/proc/net/ipv6_route").unwrap_or_default();
        self.observe(Instant::now(), selected(&dev, &v4, &v6))
    }

    fn observe(
        &mut self,
        now: Instant,
        reading: Option<(&str, Counters)>,
    ) -> (Option<String>, Option<(f64, f64)>) {
        let Some((name, current)) = reading else {
            self.previous = None;
            return (None, None);
        };
        let previous = self.previous.replace((name.to_owned(), current, now));
        let rates = previous.and_then(|(previous_name, (rx, tx), time)| {
            let elapsed = now.checked_duration_since(time)?;
            // Resume/hot-plug starts a new interval rather than showing a misleading old average.
            if previous_name != name || elapsed.is_zero() || elapsed > Duration::from_secs(10) {
                return None;
            }
            let seconds = elapsed.as_secs_f64();
            Some((
                current.0.checked_sub(rx)? as f64 / seconds,
                current.1.checked_sub(tx)? as f64 / seconds,
            ))
        });
        (Some(name.to_owned()), rates)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const DEV: &str = "wlan0: 12 1 2 3 4 5 6 7 33 0\nlo: 9 0 0 0 0 0 0 0 9 0\neth0: 100 2 1 0 4 0 0 0 800 0\ninvalid: ?\n";
    #[test]
    fn uses_best_active_default_without_counting_multiple_interfaces() {
        let routes = "wlan0 00000000 00112233 0003 0 0 800 00000000\neth0 00000000 00112233 0003 0 0 42 00000000\n";
        assert_eq!(selected(DEV, routes, ""), Some(("eth0", (100, 800))));
        let rejected = routes.replace("0003 0 0 42", "0203 0 0 42");
        assert_eq!(selected(DEV, &rejected, ""), Some(("wlan0", (12, 33))));
        let ipv6 = "00000000000000000000000000000000 00 00000000000000000000000000000000 00 fe800000000000000000000000000001 00000400 00000000 00000000 00000003 wlan0";
        assert_eq!(selected(DEV, "", ipv6), Some(("wlan0", (12, 33))));
        assert_eq!(
            selected("lo: 9 0 0 0 0 0 0 0 9", routes, ipv6),
            Some(("lo", (9, 9)))
        );
        assert_eq!(selected("", routes, ipv6), None);
    }
    #[test]
    fn first_reset_switch_disconnect_and_suspend_cannot_fabricate_speed() {
        let mut s = NetworkSampler::default();
        let start = Instant::now();
        let mut read = |ms, name, rx, tx| {
            s.observe(start + Duration::from_millis(ms), Some((name, (rx, tx))))
                .1
        };
        assert_eq!(read(0, "eth0", 1000, 70), None);
        assert_eq!(read(2000, "eth0", 1600, 170), Some((300., 50.)));
        assert_eq!(read(3000, "eth0", 10, 15), None);
        assert_eq!(read(4000, "eth0", 10, 15), Some((0., 0.)));
        assert_eq!(read(5000, "wlan0", 700, 666), None);
        assert_eq!(read(17000, "wlan0", 800, 700), None);
        assert_eq!(
            s.observe(start + Duration::from_secs(18), None),
            (None, None)
        );
        assert_eq!(
            s.observe(start + Duration::from_secs(19), Some(("wlan0", (999, 800))))
                .1,
            None
        );
    }
}

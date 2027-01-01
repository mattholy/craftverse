use super::RangePlan;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Channel {
    Main,
    Tributary,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outlet {
    Confluence,
    ClosedLake,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Bank {
    pub bed: i64,
    pub lake: bool,
    pub distance: f64,
    pub plain: f64,
}

impl RangePlan {
    fn scaled(self, d: i64) -> i64 {
        d * self.percent / 100
    }

    /// Signed offsets from the summit. Both reaches use the same downstream grade.
    pub fn reach(self, channel: Channel) -> std::ops::RangeInclusive<i64> {
        match channel {
            Channel::Main => self.scaled(-2400)..=self.scaled(2000),
            Channel::Tributary => self.scaled(-1900)..=self.scaled(-500),
        }
    }

    pub fn outlet(self, channel: Channel) -> Outlet {
        match channel {
            Channel::Main => Outlet::ClosedLake,
            Channel::Tributary => Outlet::Confluence,
        }
    }

    // Smooth along the reach in unscaled metres. All bends share endpoints
    // across chunks and every sample uses only bounded local coordinates.
    fn bend(self, domain: u64, t: f64, span: f64) -> f64 {
        let key = self.drainage.unwrap() ^ domain.wrapping_mul(0x9e3779b97f4a7c15);
        let knot = |i: i64| {
            let mut n = key.wrapping_add((i as u64).wrapping_mul(0x9e3779b97f4a7c15));
            n = (n ^ (n >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
            n = (n ^ (n >> 27)).wrapping_mul(0x94d049bb133111eb);
            (n >> 32) as f64 / (u32::MAX as f64) * 2. - 1.
        };
        let f = t / span;
        let i = f.floor() as i64;
        let u = smooth(f - i as f64);
        knot(i) * (1. - u) + knot(i + 1) * u
    }

    fn axis(self, channel: Channel, v: i64) -> i64 {
        if self.drainage.is_some() {
            let t = v as f64 * 100. / self.percent as f64;
            let main = 3072.
                + 107. * self.bend(1, t, 354.)
                + 49. * self.bend(2, t, 132.)
                + 10. * self.bend(3, t, 49.);
            let offset = match channel {
                Channel::Main => 0.,
                Channel::Tributary => {
                    let upstream = (self.scaled(-500) - v) as f64 * 100. / self.percent as f64;
                    smooth(upstream / 210.)
                        * (upstream * 0.48
                            + 58. * self.bend(4, t, 192.)
                            + 21. * self.bend(5, t, 77.))
                        .max(0.)
                }
            };
            return ((main - offset) * self.percent as f64 / 100.).round() as i64;
        }
        let bend =
            ((v + self.scaled(self.spur)).rem_euclid(self.scaled(560)) - self.scaled(280)).abs();
        let main = self.scaled(3050) * 6 + bend;
        match channel {
            Channel::Main => main / 6,
            Channel::Tributary => (main - (self.scaled(-500) - v) * 3) / 6,
        }
    }

    pub fn river_point(self, channel: Channel, v: i64) -> Option<[i64; 2]> {
        if !self.reach(channel).contains(&v) {
            return None;
        }
        Some([
            self.summit[0].checked_add(self.axis(channel, v))?,
            self.summit[1].checked_add(v)?,
        ])
    }

    // Conservative rejection before evaluating both reaches and the lake.
    pub(super) fn near_river(self, x: i64, z: i64) -> bool {
        let u = x - self.summit[0];
        let v = z - self.summit[1];
        (self.scaled(2100) - 680..=self.scaled(3250) + 920).contains(&u)
            && (self.scaled(-2400) - 680..=self.scaled(2000) + 920).contains(&v)
    }

    pub(super) fn bank(self, x: i64, z: i64) -> Bank {
        self.channel_bank(x, z, 0.)
    }

    fn valley(self, u: i64, v: i64, runoff: f64) -> Bank {
        let scale = self.percent as f64 / 100.;
        let t = v as f64 / scale;
        let mut distance = f64::INFINITY;
        for channel in [Channel::Main, Channel::Tributary] {
            let reach = self.reach(channel);
            let r = v.clamp(*reach.start(), *reach.end());
            let at = r as f64 / scale;
            let (width, key) = match channel {
                Channel::Main => (10. + 5. * smooth((at + 640.) / 260.), 6),
                Channel::Tributary => (6., 9),
            };
            let width = width
                * (1.
                    + 0.34 * self.bend(key, at, 91.)
                    + 0.17 * self.bend(key + 1, at, 27.)
                    + 0.42 * runoff);
            let d = ((u - self.axis(channel, r)) as f64).hypot((v - r) as f64);
            distance = distance.min(d - width.max(4.));
        }
        let end = self.scaled(2000);
        let dx = (u - self.axis(Channel::Main, end)) as f64;
        let dz = (v - end) as f64;
        let lake = (dx * 0.86).hypot(dz)
            - 145.
            - 28. * runoff
            - 19. * self.bend(12, dx, 79.)
            - 15. * self.bend(13, dz, 65.);
        let plain = 88. + 44. * self.bend(14, t, 306.) + 19. * self.bend(15, t, 71.);
        // Vary spacing between one-block drops along the reach. The small
        // cross-stream term staggers the lip without reversing flow. Both
        // channels share the same grade and the lake has one water level.
        let downstream =
            t + 30. * self.bend(16, t, 300.) + 6. * self.bend(17, u as f64 / scale, 90.);
        Bank {
            distance: distance.min(lake),
            lake: lake <= 0.,
            plain: plain * (1. + 0.35 * runoff),
            bed: 40 - ((downstream.clamp(-2400., 1750.) + 2400.) * 21. / 4150.).floor() as i64,
        }
    }

    fn channel_bank(self, x: i64, z: i64, runoff: f64) -> Bank {
        let u = x - self.summit[0];
        let v = z - self.summit[1];
        if self.drainage.is_some() {
            return self.valley(u, v, runoff);
        }
        let mut distance = f64::INFINITY;
        for channel in [Channel::Main, Channel::Tributary] {
            let range = self.reach(channel);
            let t = v.clamp(*range.start(), *range.end());
            let width = match channel {
                Channel::Main if t >= self.scaled(-500) => 9.0,
                Channel::Main => 6.0,
                Channel::Tributary => 4.0,
            };
            let d = ((u - self.axis(channel, t)) as f64).hypot((v - t) as f64);
            distance = distance.min(d - width - 7. * runoff);
        }
        // A level endorheic lake, with a constant grade on the approach.
        let lake = ((u - self.axis(Channel::Main, self.scaled(2000))) as f64)
            .hypot((v - self.scaled(2000)) as f64)
            - 145.0
            - 36. * runoff;
        let bed = 40 - ((v * 100 / self.percent).clamp(-2400, 1800) + 2400) / 200;
        Bank {
            plain: 80.0
                + 240.0
                    * ((u - self.scaled(3100)) as f64 / 180.0).clamp(0.0, 1.0)
                    * (1.0 - v.abs() as f64 / 1800.0).max(0.0),
            bed,
            lake: lake <= 0.0,
            distance: distance.min(lake),
        }
    }
}

fn smooth(t: f64) -> f64 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

impl super::Generator {
    pub(super) fn watershed(&self, x: i64, z: i64) -> Option<Bank> {
        let mut runoff = None;
        let mut bank = self
            .ranges(x, z)
            .filter(|p| p.near_river(x, z))
            .map(|p| {
                p.channel_bank(
                    x,
                    z,
                    *runoff.get_or_insert_with(|| {
                        let air = self.circulation(x, z);
                        (air.moisture + air.rain * 2. - 0.4).clamp(-0.25, 1.)
                    }),
                )
            })
            .filter(|b| b.distance < 604.)
            .min_by(|a, b| a.distance.total_cmp(&b.distance))?;
        // Vary the two banks independently. Never displace a channel centre
        // outside its own water, even at a narrow headwater or confluence.
        bank.distance +=
            (self.field(1301, x, z, 12) - 0.5) * 4. + (self.field(1302, x, z, 5) - 0.5) * 1.6;
        bank.plain *= 0.65 + 0.7 * self.field(1303, x, z, 107);
        Some(bank)
    }
}

impl Bank {
    pub(super) fn valley_height(self, raw: f64, terrace: f64, detail: f64) -> f64 {
        let d = self.distance;
        let shelf = self.bed as f64 + 3. + smooth(d / 45.) * (1. + 5. * terrace + 2. * detail);
        let blend = smooth((d - self.plain * 0.54) / (600. - self.plain * 0.54));
        // Ease back to *exactly* the unmodified height at the outer edge.
        // A fixed slope cap here used to produce a vertical wall at 600 m.
        let graded = shelf + (raw - shelf) * blend;
        // Preserve a gentle lower terrace even below tall ridges. Release
        // the slope limit gradually so the upper slope rejoins the mountain.
        let toe = (d - self.plain * 0.48).max(0.);
        let bench = shelf + toe * (0.32 + 0.22 * terrace + 0.12 * detail);
        graded - (graded - bench).max(0.) * (1. - smooth((d - 255.) / 345.))
    }

    /// Flatten the inner floodplain, then grade the outer bank into unmodified terrain.
    /// A bounded incision field adds gullies without mutable erosion passes.
    pub(super) fn shape(self, raw: f64, incision: f64) -> f64 {
        let floor = self.bed as f64 + 3.0;
        let rise = (self.distance - self.plain).max(0.0);
        let t = (rise / (600.0 - self.plain)).min(1.0);
        let blend = t * t * (3.0 - 2.0 * t);
        let graded = floor + (raw - floor) * blend;
        let eroded = graded - 16.0 * incision * blend * (1.0 - blend);
        eroded.min(floor + rise * 0.78).max(floor)
    }
}

impl super::ocean::Coast {
    pub(super) fn estuary(&self) -> Option<Bank> {
        let d = self.to_mouth;
        let cross = (self.v + 10240.0).abs();
        if d > 6210.0 || cross > 1000.0 {
            return None;
        }
        let fork = (1200.0 - d).max(0.0) / 4.0;
        let width = 10.0 + fork / 20.0;
        let distance = (cross - fork).hypot((d - 5600.0).max(0.0)) - width;
        (distance < 600.0).then_some(Bank {
            distance,
            lake: false,
            bed: (d.min(5600.0) / 120.0).floor() as i64 - 2,
            plain: 48.0,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terrain::{Generator, Shore, WaterBody};

    #[test]
    fn wild_reaches_stay_wet_and_meander_across_chunks() {
        let g = Generator::new(42)
            .with_wild(true)
            .with_foothills(48)
            .unwrap();
        let plan = g.region(6468, 19905).unwrap();
        assert_eq!(plan.summit, [6468, 19905]);
        let main = Channel::Main;
        assert_eq!(
            plan.river_point(main, -500),
            plan.river_point(Channel::Tributary, -500)
        );
        let mut widths = vec![];
        let mut offsets = vec![];
        let mut bars = 0;
        for ch in [main, Channel::Tributary] {
            let mut prev = None;
            for v in plan.reach(ch) {
                let [x, z] = plan.river_point(ch, v).unwrap();
                let water = g.column(x, z).water.expect("dry reach");
                if let Some((px, y)) = prev {
                    assert!(water <= y && y - water <= 1);
                    // The centre line must be traversable by face neighbours.
                    assert!(
                        (x.min(px)..=x.max(px)).all(|a| g.column(a, z).water.is_some()
                            || g.column(a, z - 1).water.is_some())
                    );
                }
                prev = Some((x, water));
                if ch == main && v > 0 && v < 1600 && v % 16 == 0 {
                    let mut width = 0;
                    for dx in -48..=48 {
                        let c = g.column(x + dx, z);
                        if c.body == Some(WaterBody::River) {
                            width += 1;
                        }
                        if c.shore == Some(Shore::Beach) && c.height >= water {
                            bars += 1;
                        }
                    }
                    widths.push(width);
                    offsets.push(x);
                }
            }
        }
        let spread = |values: &[i64]| values.iter().max().unwrap() - values.iter().min().unwrap();
        eprintln!(
            "river samples={} channel span={} widths={:?}..{:?} sand={bars}",
            offsets.len(),
            spread(&offsets),
            widths.iter().min(),
            widths.iter().max()
        );
        assert!(spread(&offsets) > 80 && spread(&widths) > 10 && bars > 0);
        assert!(Generator::restore(&g.manifest().unwrap().replace(",\"valleys\":1", "")).is_err());
    }
}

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

    fn axis(self, channel: Channel, v: i64) -> i64 {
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

    pub(super) fn bank(self, x: i64, z: i64) -> Bank {
        self.channel_bank(x, z, 0.)
    }

    fn channel_bank(self, x: i64, z: i64, runoff: f64) -> Bank {
        let u = x - self.summit[0];
        let v = z - self.summit[1];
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

impl super::Generator {
    pub(super) fn watershed(&self, x: i64, z: i64) -> Option<Bank> {
        let mut runoff = None;
        let mut bank = self
            .ranges(x, z)
            .filter(|p| p.bank(x, z).distance < 640.)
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
            .min_by(|a, b| a.distance.total_cmp(&b.distance))?;
        let runoff = runoff?;
        bank.plain *= 1. + runoff * 0.42;
        Some(bank)
    }
}

impl Bank {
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

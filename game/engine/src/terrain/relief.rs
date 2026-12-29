use super::Generator;

const REGION: i64 = 10240;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RangePlan {
    pub summit: [i64; 2],
    pub rise: i64,
    pub spur: i64,
}

impl Generator {
    pub fn range_plan(&self, i: i64, j: i64) -> Option<RangePlan> {
        let bits = self.draw(301, i, j);
        if bits.is_multiple_of(4) {
            return None;
        }
        let center = |cell: i64, n: u64| {
            cell.checked_mul(REGION)?
                .checked_add(4608 + (n % 1024) as i64)
        };
        Some(RangePlan {
            summit: [center(i, bits >> 3)?, center(j, bits >> 14)?],
            rise: 1450 + ((bits >> 24) % 401) as i64,
            spur: 1250 + ((bits >> 36) % 501) as i64,
        })
    }

    pub(super) fn region(&self, x: i64, z: i64) -> Option<RangePlan> {
        self.range_plan(x.div_euclid(REGION), z.div_euclid(REGION))
    }

    pub(super) fn relief(&self, x: i64, z: i64) -> f64 {
        let lowland = 24.0 + 120.0 * self.field(1, x, z, 640) + 12.0 * self.field(2, x, z, 96);
        let Some(plan) = self.region(x, z) else {
            return lowland;
        };
        let u = (x - plan.summit[0]) as f64;
        let v = (z - plan.summit[1]) as f64;
        // Vanish before the region boundary so both sides share the lowland field.
        let blend = ((4200.0 - u.abs().max(v.abs())) / 800.0).clamp(0.0, 1.0);
        if blend == 0.0 {
            return lowland;
        }
        let peak = plan.rise as f64;
        let spur = plan.spur as f64;
        let spine = (1.0 - v.abs() / 2300.0).max(0.0);
        let secondary = 0.76 * (1.0 - (v - spur).abs() / 1550.0).max(0.0);
        let ridge = (spine.max(secondary) - u.abs() / 2900.0).max(0.0);
        // A diagonal western spur joins the secondary summit.
        let branch = (0.76 - ((v - spur - u * 0.48).abs() / 1000.0) - u.abs() / 3500.0).max(0.0);
        let uplift = ridge.max(branch);
        let roughness = (self.field(302, x, z, 180) - 0.5) * 24.0 * uplift * (1.0 - uplift);
        let basin = 42.0 + 0.000002 * (u - 2900.0).powi(2) + 0.000002 * v * v;
        let mountain = basin + peak * uplift + roughness;
        lowland + (mountain - lowland) * blend
    }
}

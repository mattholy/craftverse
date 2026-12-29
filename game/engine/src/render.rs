use crate::Snapshot;

/// Presentation-only copy. Buttons and tick always refer to the latest completed step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RenderSnapshot {
    pub current: Snapshot,
    pub alpha: f64,
    pub camera_position: [f64; 2],
    pub camera_view: [f64; 2],
    pub marker_position: f64,
}

impl RenderSnapshot {
    pub(crate) fn interpolate(previous: Snapshot, current: Snapshot, alpha: f64) -> Self {
        let blend = |from: [i64; 2], to: [i64; 2]| {
            std::array::from_fn(|i| {
                let start = from[i] as f64;
                start + (to[i] as f64 - start) * alpha
            })
        };
        // The marker travels forward by one cell, including across the seam.
        let marker_position = if previous.position == current.position {
            f64::from(current.position)
        } else {
            (f64::from(previous.position) + alpha) % f64::from(current.track_length)
        };
        Self {
            current,
            alpha,
            camera_position: blend(previous.player.position, current.player.position),
            camera_view: blend(previous.player.view, current.player.view),
            marker_position,
        }
    }
}

use super::*;

/// Visual pose in world units. Interaction and streaming continue to use the actor.
pub struct Avatar {
    pub feet: [f32; 3],
    pub height: f32,
    pub standing: f32,
    pub crawling: bool,
}

impl Play {
    /// Move the presentation camera only. Sweep a box enclosing the near plane
    /// from the eyes, stopping at solid shapes or the edge of loaded terrain.
    /// If there isn't room behind the head, retain the first-person pose.
    pub fn third_person(&self, pose: &mut Pose, front: bool) -> Option<Avatar> {
        let spec = &self.game.actor;
        let (anchor, mut eye) = self.actor.body.origin();
        eye[0] += spec.half;
        eye[1] += self.actor.eye_height;
        eye[2] += spec.half;
        let scale = UNIT as f32;
        let height = self.actor.body.size()[1] as f32 / scale;
        let standing = spec.height as f32 / scale;
        let mut feet = pose.origin;
        feet[1] -= self.actor.eye_height as f32 / scale;
        let forward = pose.forward();
        let (s, c) = pose.yaw.sin_cos();
        let (sp, cp) = pose.pitch.sin_cos();
        let up = [-sp * c, cp, -sp * s];
        // Look over the head from behind, or center the torso from the front.
        let lift = if front { -0.31 * height } else { 0.22 * height };
        let distance = if front { 3.3 } else { -3.3 };
        let offset: [f32; 3] = std::array::from_fn(|i| forward[i] * distance + up[i] * lift);
        let radius = (pose.near * (pose.fov_y * 0.5).tan() * pose.aspect.hypot(1.) * scale)
            .clamp(112., 384.) as i32;
        // Overlapping samples are spaced less than one radius apart.
        let mut last = 0;
        for step in 1..=32 {
            let center = std::array::from_fn(|i| {
                eye[i] + (offset[i] * step as f32 * scale / 32.) as i32 - radius
            });
            let bounds = Aabb::new(anchor, center, [2 * radius; 3]).ok()?;
            if !self.space().overlaps(bounds).is_ok_and(|v| v.is_empty()) {
                break;
            }
            last = step;
        }
        if last < 9 {
            return None;
        }
        pose.origin = std::array::from_fn(|i| pose.origin[i] + offset[i] * last as f32 / 32.);
        if front {
            pose.yaw += std::f32::consts::PI;
            pose.pitch = -pose.pitch;
        }
        Some(Avatar {
            feet,
            height,
            standing,
            crawling: self.current_posture() == Posture::Crawl,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn camera_stops_before_walls_and_never_moves_the_actor() {
        let mut play = Play::new(42, true);
        let eye = play.eye().try_into().unwrap();
        let initial = Pose {
            origin: eye,
            yaw: 0.,
            pitch: 0.,
            fov_y: 70f32.to_radians(),
            aspect: 1.6,
            near: 0.04,
            far: 4096.,
        };
        let [x, y, z] = eye.map(|n| n.floor() as i64);
        for dx in -4..=4 {
            for dy in -1..=1 {
                play.world.set(Block([x + dx, y + dy, z]), None).unwrap();
            }
        }
        let mut rear = initial;
        assert!(play.third_person(&mut rear, false).is_some());
        assert!(rear.origin[0] < eye[0] - 3.);
        let mut front = initial;
        assert!(play.third_person(&mut front, true).is_some());
        assert!(front.origin[0] > eye[0] + 3. && front.forward()[0] < -0.99);
        let solid = play.voxel(play.materials.build[1].1);
        play.world.set(Block([x - 3, y, z]), Some(solid)).unwrap();
        let mut clipped = initial;
        assert!(play.third_person(&mut clipped, false).is_some());
        assert!(clipped.origin[0] > (x - 2) as f32);
        play.world.set(Block([x - 1, y, z]), Some(solid)).unwrap();
        let mut blocked = initial;
        assert!(play.third_person(&mut blocked, false).is_none());
        assert_eq!(blocked, initial);
        assert_eq!(play.eye(), eye);
    }
}

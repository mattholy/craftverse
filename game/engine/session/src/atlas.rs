//! Only the host can mark the current feet or discover a chunk.
use super::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Atlas {
    seen: BTreeSet<(StableId, i64, i64)>,
    marks: BTreeSet<(StableId, [i64; 3])>,
}
impl Atlas {
    pub fn empty(&self) -> bool {
        self.seen.is_empty() && self.marks.is_empty()
    }
    pub fn valid(&self, p: &Play) -> bool {
        let instance = |id: &StableId| {
            p.catalog
                .template(p.game.template.as_str())
                .unwrap()
                .instances
                .iter()
                .find(|s| &s.id == id)
        };
        self.seen.len() <= 65536
            && self.marks.len() <= 64
            && self.seen.iter().all(|(id, x, z)| {
                instance(id).is_some() && [x, z].iter().all(|v| v.unsigned_abs() <= 1 << 26)
            })
            && self.marks.iter().all(|(id, xyz)| {
                xyz.iter().all(|n| n.unsigned_abs() < 1 << 30)
                    && instance(id).is_some_and(|s| {
                        let [a, b] = p.catalog.dimension(s.dimension.as_str()).unwrap().bounds;
                        (a..b).contains(&xyz[1])
                    })
            })
    }
}
impl Play {
    pub(super) fn explore(&mut self) {
        if self.atlas.seen.len() < 65536 {
            let ChunkPos(x, z) = self.actor.body.origin().0.into();
            self.atlas.seen.insert((self.instance.clone(), x, z));
        }
    }
    pub(super) fn pin(&mut self) -> bool {
        if self.dead() {
            return false;
        }
        let k = (self.instance.clone(), self.actor.body.origin().0.0);
        self.atlas.marks.remove(&k) || (self.atlas.marks.len() < 64 && self.atlas.marks.insert(k))
    }
    pub(super) fn map_view(&self) -> String {
        let here = self.actor.body.origin().0;
        let ChunkPos(x, z) = here.into();
        let mut tiles = vec![];
        let d = self.sampler();
        for j in -5..=5 {
            for i in -5..=5 {
                let (u, v) = (x + i, z + j);
                let visited =
                    self.atlas.seen.contains(&(self.instance.clone(), u, v)) || (i == 0 && j == 0);
                let mark = self.atlas.marks.iter().any(|(id, m)| {
                    id == &self.instance && ChunkPos::from(Block(*m)) == ChunkPos(u, v)
                });
                let color = visited.then(|| {
                    let col = self.column_data(d.as_ref(), u * SIDE + 8, v * SIDE + 8);
                    if col[0] == i32::MIN {
                        return 0x192f3d;
                    }
                    self.materials.entries[if col[1] > col[0] {
                        col[6] as usize
                    } else {
                        col[2] as usize
                    }]
                    .rgb
                });
                tiles.push((color, mark))
            }
        }
        let marks = self
            .atlas
            .marks
            .iter()
            .filter(|(id, _)| id == &self.instance)
            .map(|(_, point)| point)
            .collect::<Vec<_>>();
        serde_json::json!({"gate":self.on_gate(),"travel":self.game.travel,"ticks":self.journey.elapsed(&self.instance),"position":here.0,"instance":self.instance,"tiles":tiles,"marks":marks,
            "visited":self.atlas.seen.iter().filter(|(id,_,_)|id==&self.instance).count(),
            "pinned":self.atlas.marks.contains(&(self.instance.clone(),here.0))})
        .to_string()
    }
}

#[test]
fn map_is_personal_scoped_and_bounded() {
    let mut p = Play::new(42, true);
    assert_eq!(p.command(p.epoch(), r#""pin""#), "ok");
    assert_eq!(p.command(p.epoch(), r#"{"pin":[1,2,3]}"#), "rejected");
    for i in 0..110 {
        if i < 10 {
            p.stream();
        }
        p.step(0., 0., 100., true, false, i == 0);
    }
    let save = p.player();
    let mut q = Play::new(42, true);
    assert!(q.restore_player(&save));
    assert_eq!(q.map_view(), p.map_view());
    assert!(q.atlas.seen.len() > 1);
    let mut bad: serde_json::Value = serde_json::from_str(&save).unwrap();
    bad["atlas"]["marks"][0][0] = serde_json::json!("bad:world:other");
    assert!(!q.restore_player(&bad.to_string()));
    assert_eq!(q.player(), save);
}

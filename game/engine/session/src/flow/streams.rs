//! Source-fed flow. Full cells persist, thinner streams need a live upstream neighbour.
use super::*;
use craftverse_engine::physics::Shape;

type Pos = [i64; 3];
struct Stream {
    voxel: Voxel,
    full: u8,
    primary: bool,
    cells: Vec<(Pos, u8)>,
    arrivals: Vec<Block>,
}

impl Stream {
    // Terrain liquid outside the active queue is a resting source.
    fn level(&self, p: &Play, pos: Pos) -> u8 {
        if p.world.get(Block(pos)) != Ok(Some(self.voxel)) {
            return 0;
        }
        self.cells
            .iter()
            .find(|v| v.0 == pos)
            .map_or(self.full, |v| v.1)
    }

    fn supplied(&self, p: &Play, neighbours: &[Pos; 6]) -> u8 {
        let [below, _, _, _, _, above] = *neighbours;
        let mut sources = 0;
        let mut strongest = 0;
        for &side in &neighbours[1..5] {
            let level = self.level(p, side);
            sources += usize::from(level == self.full);
            strongest = strongest.max(level);
        }
        if self.primary
            && sources >= 2
            && (self.level(p, below) == self.full
                || matches!(p.world.get(Block(below)),Ok(Some(v)) if p.shapes.shape(v)==Shape::Full))
        {
            return self.full;
        }
        if self.level(p, above) > 0 {
            return self.full - 1;
        }
        strongest.saturating_sub(1)
    }

    fn spread(&mut self, p: &mut Play, pos: Pos, level: u8) {
        if self.cells.len() >= 512 || !p.loaded.contains(&Block(pos).into()) {
            return;
        }
        if p.flow_into(Block(pos), None, self.voxel).is_some() {
            self.cells.push((pos, level));
            self.arrivals.push(Block(pos));
        }
    }

    fn advance(&mut self, p: &mut Play) {
        let n = self.cells.len().min(32);
        // Retain every level while sampling. A pending thin cell must never look like a source.
        let batch = self.cells[..n].to_vec();
        self.cells.rotate_left(n);
        for (pos, old) in batch {
            let at = Block(pos);
            if !p.loaded.contains(&at.into()) {
                continue;
            }
            if p.world.get(at) != Ok(Some(self.voxel)) {
                self.cells.retain(|v| v.0 != pos);
                continue;
            }
            let neighbours = around(pos);
            let mut level = old;
            if old != self.full {
                // A missing upstream chunk is not evidence that the stream dried up.
                if neighbours[1..]
                    .iter()
                    .any(|&a| !p.loaded.contains(&Block(a).into()))
                {
                    continue;
                }
                level = self.supplied(p, &neighbours);
                if level == 0 {
                    if let Ok(commit) = p.world.edit([(at, None)]) {
                        p.record_commit(commit);
                        self.cells.retain(|v| v.0 != pos);
                    }
                    continue;
                }
                if level != old
                    && let Some(entry) = self.cells.iter_mut().find(|v| v.0 == pos)
                {
                    entry.1 = level;
                }
            }
            if !self.primary && p.react_secondary(at, level == self.full, true) {
                // The active queue lives here until the batch finishes.
                if p.world.get(at) != Ok(Some(self.voxel)) {
                    self.cells.retain(|v| v.0 != pos);
                }
                continue;
            }
            let below = neighbours[0];
            if self.level(p, below) == 0 {
                self.spread(p, below, self.full - 1);
            }
            if level > 1
                && (self.level(p, below) == self.full
                    || matches!(p.world.get(Block(below)),Ok(Some(v)) if v != self.voxel))
            {
                for &side in &neighbours[1..5] {
                    self.spread(p, side, level - 1);
                }
            }
        }
    }
}

impl Play {
    pub(super) fn source_flow(&mut self, index: usize, full: u8, primary: bool) {
        let voxel = self.voxel(index);
        let cycle = self.sim.cycles.get_mut(&self.instance).unwrap();
        let mut stream = Stream {
            voxel,
            full,
            primary,
            cells: std::mem::take(if primary {
                &mut cycle.water
            } else {
                &mut cycle.secondary
            }),
            arrivals: Vec::new(),
        };
        stream.advance(self);
        let cycle = self.sim.cycles.get_mut(&self.instance).unwrap();
        if primary {
            cycle.water = stream.cells;
        } else {
            cycle.secondary = stream.cells;
        }
        for at in stream.arrivals {
            if primary && self.rules.catalog.has_absorbents() {
                self.absorb_near(at);
            }
            self.fluid_contact(at);
            if !primary {
                self.ignite(at.0);
            }
        }
    }

    pub(crate) fn wake_sources(&mut self, at: Block) {
        let Some(f) = self.game.fluid.as_ref().filter(|f| f.renewable) else {
            return;
        };
        let water = self.voxel(self.materials.liquid);
        let cells = &mut self
            .sim
            .cycles
            .entry(self.instance.clone())
            .or_default()
            .water;
        for &pos in &around(at.0)[1..] {
            if cells.len() < 512
                && self.world.get(Block(pos)) == Ok(Some(water))
                && !cells.iter().any(|v| v.0 == pos)
            {
                cells.push((pos, f.volume));
                self.sim.dirty = true;
            }
        }
    }
}

//! View-dependent cube-sphere patches. Heights, normals and materials are
//! cached in the rotating frame. Only camera-relative vertices reach Metal.
use klone::{
    flight::{Body, Vec3},
    terrain::{MAX_HEIGHT, Terrain},
};
use std::collections::HashMap;
#[path = "trees.rs"]
mod trees;
pub use trees::Tree;

// One shared index buffer in host.m covers all 8 x 8 patches.
const N: usize = 8;
const ROW: usize = N + 1;
pub const COUNT: usize = ROW * ROW;

#[repr(C)]
#[derive(Clone, Copy, PartialEq)]
pub struct Vertex {
    view: [f32; 3],
    normal: [f32; 3],
    material: f32,
    biome: i16, // negative on Lune
    cover: u16,
}

#[derive(Clone, Copy, Eq, PartialEq, Hash)]
struct Tile {
    face: u8,
    level: u8,
    x: u32,
    y: u32,
}

impl Tile {
    // All free axes increase in the same direction across cube faces.
    // Dyadic coordinates give identical samples on both sides of an edge.
    fn cube(self, x: f64, y: f64) -> Vec3 {
        let size = 2. / (1u32 << self.level) as f64;
        let u = (self.x as f64 + x) * size - 1.;
        let v = (self.y as f64 + y) * size - 1.;
        let sign = if self.face & 1 == 0 { 1. } else { -1. };
        match self.face / 2 {
            0 => Vec3::new(sign, u, v),
            1 => Vec3::new(u, sign, v),
            _ => Vec3::new(u, v, sign),
        }
    }
}

#[derive(Clone, Copy)]
struct Point {
    pos: Vec3,
    normal: Vec3,
    material: f64,
    biome: f64,
    cover: f64,
}

impl Point {
    fn blend(self, parent: Self, t: f64) -> Self {
        if t >= 1. {
            return parent;
        }
        Self {
            pos: self.pos + (parent.pos - self.pos) * t,
            normal: self.normal + (parent.normal - self.normal) * t,
            material: self.material + (parent.material - self.material) * t,
            cover: self.cover + (parent.cover - self.cover) * t,
            biome: self.biome + (parent.biome - self.biome) * t,
        }
    }
}

struct Patch {
    used: u64,
    points: Box<[Point; COUNT]>,
    grove: Option<trees::Grove>,
}

impl Patch {
    fn generate(terrain: &Terrain, body: Body, tile: Tile, width: f64) -> Self {
        // A one-sample border gives adjacent tiles matching central differences.
        const SIDE: usize = ROW + 2;
        let grid: [_; SIDE * SIDE] = std::array::from_fn(|i| {
            let x = (i % SIDE) as f64 - 1.;
            let y = (i / SIDE) as f64 - 1.;
            let unit = tile.cube(x / N as f64, y / N as f64).normalized();
            let s = terrain.mesh_sample(body, unit, width / N as f64);
            (unit * (body.radius() + s.height), s)
        });
        let points = Box::new(std::array::from_fn(|i| {
            let k = (i / ROW + 1) * SIDE + i % ROW + 1;
            let (pos, s) = grid[k];
            let dx = grid[k + 1].0 - grid[k - 1].0;
            let dy = grid[k + SIDE].0 - grid[k - SIDE].0;
            let n = dx.cross(dy).normalized();
            Point {
                pos,
                normal: if n.dot(pos) < 0. { n * -1. } else { n },
                material: s.material,
                cover: if body == Body::Vale && s.material > 0. {
                    trees::cover(pos, s.biome, width / N as f64)
                } else {
                    0.
                },
                biome: if body == Body::Lune { -1. } else { s.biome },
            }
        }));
        Self {
            used: 0,
            points,
            grove: None,
        }
    }
}

#[derive(Default)]
pub struct Instances {
    pub models: Vec<Tree>,
    pub sprites: Vec<Tree>,
}

#[derive(Default)]
pub struct Landscape {
    pub trees: Instances,
    pub vertices: Vec<Vertex>,
    cache: [HashMap<Tile, Patch>; 2],
    terrain: Terrain,
    frame: u64,
}

pub struct View {
    pub axes: [Vec3; 3], // inertial right, up and forward
    pub size: [f64; 2],
    pub focal: f64,
    /// Angular feature threshold in radians after any lens magnification.
    pub angle: f64,
    pub map: bool,
    pub time: f64,
}

struct Observer<'a> {
    terrain: &'a Terrain,
    body: Body,
    axes: [Vec3; 3],
    eye: Vec3,
    lod_eye: Vec3,
    projection: f64,
    altitude: f64,
    horizon: f64,
    tan: [f64; 2],
    angle: f64,
}

impl Landscape {
    pub fn begin(&mut self) {
        self.vertices.clear();
        self.trees.models.clear();
        self.trees.sprites.clear();
        self.frame += 1;
        for cache in &mut self.cache {
            // Keep a small working set through camera motion and LOD changes.
            if cache.len() > 1200 {
                cache.retain(|_, p| p.used + 1 >= self.frame);
            }
        }
    }

    fn sync(&mut self, terrain: &Terrain) {
        if self.terrain.same_snapshot(terrain) {
            return;
        }
        let changed = terrain.changes_since(&self.terrain);
        for (body, cache) in [Body::Vale, Body::Lune].into_iter().zip(&mut self.cache) {
            cache.retain(|&tile, patch| {
                // Normalization of a cube face is nonexpanding. Include
                // both corner half-widths and the ghost ring used for
                // normals, including samples across an adjacent face.
                let width = body.radius() * (2. / (1u32 << tile.level) as f64);
                let step = width / N as f64;
                let halo = std::f64::consts::SQRT_2 * (width * 0.5 + step);
                let center = tile.cube(0.5, 0.5).normalized();
                if patch.grove.is_some() && changed.affects(body, center, halo) {
                    patch.grove = None;
                }
                !changed.affects_grid(body, center, halo, step)
            });
        }
        self.terrain = terrain.clone();
    }

    pub fn draw(&mut self, terrain: &Terrain, body: Body, from_center: Vec3, view: &View) {
        self.sync(terrain);
        let r = body.radius();
        let range = from_center.len();
        if range <= 0. || r * view.focal < range {
            return;
        }
        let spin = |v: Vec3| v.rotated(Vec3::Z, body.angular_speed() * view.time);
        let eye = spin(from_center);
        let up = eye * range.recip();
        let altitude = range - r - terrain.sample(body, up, 0.).height;
        if altitude <= 0. {
            return;
        }
        // Split when one cell spans more than the requested angle.
        // Normalize lengths by the radius of the body being viewed.
        let projection = 2.65 * N as f64 * view.angle.tan();
        let inner = r - MAX_HEIGHT;
        let observer = Observer {
            terrain,
            body,
            axes: view.axes.map(spin),
            eye,
            lod_eye: up * (1. + altitude / r),
            projection,
            angle: view.angle,
            altitude: altitude / r,
            horizon: (range * range - inner * inner).max(0.).sqrt() + (4. * r * MAX_HEIGHT).sqrt(),
            tan: view.size.map(|s| s * 0.5 / view.focal),
        };
        // A root covers an entire cube face. Cull the body as a whole
        // before allocating even those six grids.
        if !observer.visible(eye * -1., r + MAX_HEIGHT) {
            return;
        }
        let cache = &mut self.cache[usize::from(body == Body::Lune)];
        for face in 0..6 {
            let tile = Tile {
                face,
                level: 0,
                x: 0,
                y: 0,
            };
            let trees = (body == Body::Vale && !view.map).then_some(&mut self.trees);
            observer.visit(cache, self.frame, tile, &mut self.vertices, trees);
        }
    }
}

impl Observer<'_> {
    fn lod(&self, cube: Vec3) -> f64 {
        // Angular span is proportional to interval / eye distance. Use
        // the same reference surface at every level, even at a face seam.
        let distance = (cube.normalized() - self.lod_eye).len();
        // The apparent area of a patch contracts at a shallow angle.
        // Use the square root for a linear span, keeping a lower bound
        // for silhouettes. Limit its gradient to preserve edge morphs.
        let grazing = (distance / self.altitude).clamp(1., 6.25).sqrt();
        let lod = distance * (self.projection * grazing).min(0.65);
        // Keep Lune's largest impact basins even at system scale. Level
        // three has a 6.25 km grid, four samples across the largest bowls.
        if self.body == Body::Lune {
            lod.min(0.8)
        } else {
            lod
        }
    }

    fn visible(&self, delta: Vec3, bound: f64) -> bool {
        if delta.dot(delta) > (self.horizon + bound).powi(2) {
            return false;
        }
        let z = delta.dot(self.axes[2]);
        z > -bound
            && (0..2).all(|i| {
                delta.dot(self.axes[i]).abs() <= z * self.tan[i] + bound * (1. + self.tan[i])
            })
    }

    fn visit(
        &self,
        cache: &mut HashMap<Tile, Patch>,
        frame: u64,
        tile: Tile,
        out: &mut Vec<Vertex>,
        mut trees: Option<&mut Instances>,
    ) {
        let size = 2. / (1u32 << tile.level) as f64;
        let width = self.body.radius() * size;
        let center = tile.cube(0.5, 0.5);
        let offset = ((tile.y as usize % 2) * ROW + tile.x as usize % 2) * (N / 2);
        let parent = (tile.level > 0).then(|| Tile {
            face: tile.face,
            level: tile.level - 1,
            x: tile.x / 2,
            y: tile.y / 2,
        });
        // The parent already has a sample at this tile's centre. Include
        // room for curvature, unresolved relief and moving edge vertices.
        if let Some(key) = parent {
            let mid = cache[&key].points[offset + (ROW + 1) * (N / 4)].pos;
            if !self.visible(mid - self.eye, 1.1 * width) {
                return;
            }
        }
        let patch = cache
            .entry(tile)
            .or_insert_with(|| Patch::generate(self.terrain, self.body, tile, width));
        patch.used = frame;
        // One permanent scatter grid per 293 m patch, independent of the
        // visible mesh level. Skip generation outside the tallest tree's range.
        if tile.level == 12
            && let Some(output) = trees.as_deref_mut()
        {
            let delta = patch.points[COUNT / 2].pos - self.eye;
            if delta.len() < width + 14. / (0.95 * self.angle) {
                let grove = patch
                    .grove
                    .get_or_insert_with(|| trees::Grove::generate(tile, self.terrain));
                grove.emit(self, &mut output.models, &mut output.sprites);
            }
        }

        if self.lod(center) < 2.65 * size && width > N as f64 * 1.5 {
            for y in 0..2 {
                for x in 0..2 {
                    let child = Tile {
                        face: tile.face,
                        level: tile.level + 1,
                        x: tile.x * 2 + x,
                        y: tile.y * 2 + y,
                    };
                    self.visit(cache, frame, child, out, trees.as_deref_mut());
                }
            }
            return;
        }

        if tile.level == 0 && !self.visible(patch.points[COUNT / 2].pos - self.eye, width) {
            return;
        }
        let patch = &cache[&tile];
        let parent = parent.map(|key| &cache[&key]);
        let view = |v: Vec3| self.axes.map(|axis| v.dot(axis) as f32);
        out.reserve(COUNT);
        for (i, &point) in patch.points.iter().enumerate() {
            let mut p = point;
            if let Some(parent) = parent {
                let (x, y) = (i % ROW, i / ROW);
                let cube = tile.cube(x as f64 / N as f64, y as f64 / N as f64);
                // The distance varies by at most sqrt(1/2) tile widths from
                // the centre. At a split the parent is still full resolution
                // (2.65 + .71), its children fully collapsed (2*(2.65 - .71)).
                // Odd edge vertices snap onto the same coarse endpoint.
                let t = (self.lod(cube) / size - 3.36) / 0.52;
                if t > 0. {
                    p = point.blend(parent.points[offset + (y / 2) * ROW + x / 2], t);
                }
            }
            out.push(Vertex {
                view: view(p.pos - self.eye),
                normal: view(p.normal),
                material: p.material as f32,
                biome: (p.biome * 32767.) as i16,
                cover: (p.cover * 65535.) as u16,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view() -> View {
        View {
            axes: [Vec3::X, Vec3::Z, Vec3::Y * -1.],
            size: [1440., 900.],
            focal: 1200.,
            angle: 0.5_f64.to_radians(),
            map: false,
            time: 0.,
        }
    }

    #[test]
    fn flight_streams_trees_and_map_keeps_only_canopy_color() {
        let mut mesh = Landscape::default();
        let terrain = Terrain::default();
        let mut view = view();
        view.axes = [Vec3::X, Vec3::Y, Vec3::Z * -1.];
        let eye = Vec3::new(19., Body::Vale.radius() + 10., -80.);
        mesh.begin();
        mesh.draw(&terrain, Body::Vale, eye, &view);
        assert!(!mesh.trees.models.is_empty());
        assert!(!mesh.trees.sprites.is_empty());
        view.map = true;
        mesh.begin();
        mesh.draw(&terrain, Body::Vale, eye, &view);
        assert!(mesh.trees.models.is_empty() && mesh.trees.sprites.is_empty());
        assert!(mesh.vertices.iter().any(|v| v.cover > 0));
    }

    #[test]
    fn lod_reuses_tiles_and_culls_distant_or_offscreen_bodies() {
        let mut mesh = Landscape::default();
        let view = view();
        let body = Body::Lune;
        let near = Vec3::Y * (body.radius() + 1200.);
        mesh.begin();
        mesh.draw(&Terrain::default(), body, near, &view);
        let cached = mesh.cache[1].len();
        let count = mesh.vertices.len();
        assert!(count > COUNT && count.is_multiple_of(COUNT));
        assert!(mesh.vertices.iter().all(|v| v.view[2] > 0. && v.biome < 0));
        mesh.begin();
        mesh.draw(&Terrain::default(), body, near, &view);
        assert_eq!(mesh.cache[1].len(), cached);
        assert_eq!(mesh.vertices.len(), count);
        mesh.begin();
        mesh.draw(&Terrain::default(), body, Vec3::Y * 15_000_000., &view);
        let far = mesh.vertices.len();
        assert!(far > 0);
        // Only impact basins dip this far below the reference radius.
        let deepest = mesh
            .vertices
            .iter()
            .map(|v| {
                let [x, y, z] = v.view.map(f64::from);
                Vec3::new(x, y, 15_000_000. - z).len() - body.radius()
            })
            .fold(f64::INFINITY, f64::min);
        assert!(deepest < -700., "missing distant craters ({deepest} m)");
        mesh.begin();
        mesh.draw(&Terrain::default(), body, Vec3::Y * 600000., &view);
        assert!(
            mesh.vertices.len() > far,
            "lunar disc gains detail on approach"
        );
        mesh.begin();
        mesh.draw(&Terrain::default(), body, Vec3::X * 15_000_000., &view);
        mesh.draw(&Terrain::default(), body, Vec3::Y * 1e12, &view);
        assert!(mesh.vertices.is_empty());
    }

    #[test]
    fn finer_angles_resolve_both_bodies_earlier() {
        for body in [Body::Vale, Body::Lune] {
            let mut mesh = Landscape::default();
            let mut view = view();
            let mut previous = 0;
            for degrees in [1.2_f64, 0.8, 0.5, 0.35] {
                view.angle = degrees.to_radians();
                mesh.begin();
                mesh.draw(
                    &Terrain::default(),
                    body,
                    Vec3::Y * (2.2 * body.radius()),
                    &view,
                );
                let count = mesh.vertices.len();
                assert!(
                    count > previous,
                    "{body:?} at {degrees}° ({count} vs {previous})"
                );
                previous = count;
            }
        }
    }

    #[test]
    fn t07_cut_across_faces_matches_a_cold_view_and_reverts() {
        let base = Terrain::default();
        let body = Body::Lune;
        let up = (Vec3::X + Vec3::Y).normalized();
        let mut edited = base.clone();
        edited.excavate(body, up, 16., 0.5).unwrap();
        let restored = Terrain::decode(&edited.encode()).unwrap();
        let right = up.cross(Vec3::Z).normalized();
        let mut view = view();
        view.axes = [right, right.cross(up), up * -1.];
        let eye = up * (body.radius() + base.height(body, up, 0.) + 5.);
        let mut mesh = Landscape::default();
        mesh.begin();
        mesh.draw(&base, body, eye, &view);
        let before = mesh.vertices.clone();
        let count = mesh.cache[1].len();
        mesh.begin();
        mesh.sync(&edited);
        let retained = mesh.cache[1].len();
        assert!(retained > 0 && retained < count);
        mesh.draw(&edited, body, eye, &view);
        let mut cold = Landscape::default();
        cold.begin();
        cold.draw(&restored, body, eye, &view);
        assert!(mesh.vertices == cold.vertices && mesh.vertices != before);

        let mut seam = HashMap::new();
        let mut worst = 0_f64;
        for v in &mesh.vertices {
            let [x, y, z] = v.view.map(f64::from);
            if z <= 0. || x * x + y * y > 16. {
                continue;
            }
            let point = eye + view.axes[0] * x + view.axes[1] * y + view.axes[2] * z;
            let reference = base.height(body, point.normalized(), 0.) - 0.5;
            worst = worst.max((point.len() - body.radius() - reference).abs());
            if x == 0. {
                *seam
                    .entry([v.view[1].to_bits(), v.view[2].to_bits()])
                    .or_insert(0) += 1;
            }
        }
        eprintln!(
            "cut discarded {} of {count} tiles, {} shared vertices, peak height error {worst:.3e} m",
            count - retained,
            seam.len()
        );
        // Both adjacent faces emitted the exact same coordinates.
        assert!(seam.len() > 4 && seam.values().all(|&copies| copies >= 2));
        assert!(worst < 0.01);
        mesh.begin();
        mesh.draw(&base, body, eye, &view);
        assert!(mesh.vertices == before);
    }

    #[test]
    fn mixed_lod_and_cube_edges_are_watertight() {
        let mut mesh = Landscape::default();
        // Aim at a corner where three cube faces meet, across several levels.
        let up = Vec3::new(1., 1., 1.).normalized();
        let right = up.cross(Vec3::Z).normalized();
        let mut view = view();
        view.axes = [right, right.cross(up), up * -1.];
        view.size = [2800., 1500.];
        mesh.begin();
        mesh.draw(&Terrain::default(), Body::Lune, up * 205000., &view);
        let mut edges = HashMap::new();
        for tile in mesh.vertices.chunks_exact(COUNT) {
            let mut edge = |i: usize, j: usize| {
                let mut pair = [
                    tile[i].view.map(f32::to_bits),
                    tile[j].view.map(f32::to_bits),
                ];
                pair.sort();
                if pair[0] != pair[1] {
                    *edges.entry(pair).or_insert(0) += 1;
                }
            };
            for i in 0..N {
                edge(i, i + 1);
                edge(N * ROW + i, N * ROW + i + 1);
                edge(i * ROW, (i + 1) * ROW);
                edge(i * ROW + N, (i + 1) * ROW + N);
            }
        }
        let mut shared = 0;
        for (ends, uses) in edges {
            let [x, y, z] = ends[0].map(f32::from_bits);
            if x.abs() < z && y.abs() < 0.55 * z {
                assert_eq!(uses, 2, "unmatched edge at {x}, {y}, {z}");
                shared += 1;
            }
        }
        assert!(shared > 100);
    }

    #[test]
    #[ignore = "release-mode terrain timing"]
    fn terrain_cost() {
        use std::time::Instant;
        for body in [Body::Vale, Body::Lune] {
            for height in [20., 5000., 90000., 700000., 12000000.] {
                let mut mesh = Landscape::default();
                let mut view = view();
                let eye =
                    Vec3::Y * (body.radius() + klone::terrain::height(body, Vec3::Y, 0.) + height);
                let start = Instant::now();
                mesh.begin();
                mesh.draw(&Terrain::default(), body, eye, &view);
                let cold = start.elapsed();
                let start = Instant::now();
                for i in 1..=120 {
                    mesh.begin();
                    view.time = i as f64 / 60.;
                    mesh.draw(&Terrain::default(), body, eye, &view);
                    std::hint::black_box(&mesh.vertices);
                }
                eprintln!(
                    "{body:?} {height:>8} m: cold {cold:?} moving mean {:?}, {} vertices, {} cached",
                    start.elapsed() / 120,
                    mesh.vertices.len(),
                    mesh.cache.iter().map(|c| c.len()).sum::<usize>()
                );
            }
        }
    }
}

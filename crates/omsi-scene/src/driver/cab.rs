//! What a driver's body must keep clear of: the bus's own triangles round the seat, in the
//! bus's frame, in a small tree that is asked how deep a limb (a line with a thickness) is in
//! them, or whether the way from the middle of a limb to its skin goes through one of them.
//!
//! The bus is no closed body but sheets seen from one side or from both, so "inside" has no
//! meaning here: a limb is as deep in a sheet as its thickness reaches past it, and what goes
//! right through one is as deep as its shorter end sticks out beyond.
//!
//! The steering wheel turns, so its own mesh is left out and a ring and a dish stand for it at
//! every angle at once. Doors near the seat are there twice, shut and open.

use glam::{Mat4, Vec3};

/// What a triangle belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Part {
    /// Walls, floor, dashboard, panels, glass.
    Fixed,
    /// The driver's seat: the body rests on it.
    Seat,
    /// A door, in one of its two positions.
    Door,
    /// A pedal: the feet stand on it.
    Pedal,
    /// The steering wheel's rim (a ring as thick as its tube) and what is within it.
    Rim,
    Hub,
    /// The gear lever: the hand that works it is on it.
    Lever,
}

/// Which parts a question is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Parts(u8);

impl Parts {
    pub const ALL: Parts = Parts(0x7f);

    fn bit(p: Part) -> u8 {
        1 << p as u8
    }

    pub fn without(self, p: Part) -> Parts {
        Parts(self.0 & !Self::bit(p))
    }

    pub fn with(self, p: Part) -> Parts {
        Parts(self.0 | Self::bit(p))
    }

    pub fn only(p: Part) -> Parts {
        Parts(Self::bit(p))
    }

    pub fn has(self, p: Part) -> bool {
        self.0 & Self::bit(p) != 0
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Tri {
    pub v: [Vec3; 3],
    pub part: Part,
    /// How far the solid reaches round the triangle (the rim's tube; 0 for a sheet).
    pub thick: f32,
    /// The mesh it is from (index into the vehicle's; `u32::MAX` for the wheel's stand-in).
    pub mesh: u32,
    /// No limb is deeper in it than this (m): in a switch or a stalk, which is less than a hand,
    /// as deep as that is thick.
    pub most: f32,
}

/// A mesh with no side longer than this (m) is a switch, a key, a stalk.
pub const SMALL: f32 = 0.16;

impl Tri {
    fn bounds(&self) -> (Vec3, Vec3) {
        let [a, b, c] = self.v;
        let t = Vec3::splat(self.thick);
        (a.min(b).min(c) - t, a.max(b).max(c) + t)
    }
}

/// How a limb and the bus stand: `depth` over 0 is that deep (m), under 0 that far off.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Contact {
    pub depth: f32,
    /// Where (on the triangle) and which.
    pub at: Vec3,
    pub tri: u32,
}

#[derive(Clone, Copy, Debug)]
struct Node {
    lo: Vec3,
    hi: Vec3,
    /// A leaf's first triangle in `order` and their number; an inner node has 0 of them and its
    /// children at `first` and `first + 1`.
    first: u32,
    n: u32,
}

/// The triangles round a seat and the tree over them.
#[derive(Clone, Debug, Default)]
pub struct Cab {
    tris: Vec<Tri>,
    nodes: Vec<Node>,
}

const LEAF: usize = 6;

impl Cab {
    pub fn new(mut tris: Vec<Tri>) -> Cab {
        tris.retain(|t| t.v.iter().all(|p| p.is_finite()));
        let mut nodes = Vec::with_capacity(tris.len() / 2 + 1);
        if !tris.is_empty() {
            nodes.push(Node { lo: Vec3::ZERO, hi: Vec3::ZERO, first: 0, n: tris.len() as u32 });
            let mut open = vec![0usize];
            while let Some(k) = open.pop() {
                let (first, n) = (nodes[k].first as usize, nodes[k].n as usize);
                let own = &mut tris[first..first + n];
                let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
                let (mut cl, mut ch) = (lo, hi);
                for t in own.iter() {
                    let (a, b) = t.bounds();
                    (lo, hi) = (lo.min(a), hi.max(b));
                    let c = a + b;
                    (cl, ch) = (cl.min(c), ch.max(c));
                }
                nodes[k].lo = lo;
                nodes[k].hi = hi;
                let size = ch - cl;
                if n <= LEAF || size.max_element() <= 1e-6 {
                    continue;
                }
                let axis = if size.x >= size.y && size.x >= size.z { 0 } else if size.y >= size.z { 1 } else { 2 };
                let key = |t: &Tri| {
                    let (a, b) = t.bounds();
                    a[axis] + b[axis]
                };
                let mid = n / 2;
                own.select_nth_unstable_by(mid, |a, b| key(a).total_cmp(&key(b)));
                let at = nodes.len();
                nodes.push(Node { lo, hi, first: first as u32, n: mid as u32 });
                nodes.push(Node { lo, hi, first: (first + mid) as u32, n: (n - mid) as u32 });
                nodes[k].first = at as u32;
                nodes[k].n = 0;
                open.push(at);
                open.push(at + 1);
            }
        }
        Cab { tris, nodes }
    }

    pub fn tris(&self) -> &[Tri] {
        &self.tris
    }

    /// Every triangle whose box meets the box `lo..hi`.
    fn near(&self, lo: Vec3, hi: Vec3, mut f: impl FnMut(u32, &Tri)) {
        if self.nodes.is_empty() {
            return;
        }
        let mut open = [0u32; 64];
        let mut n = 1;
        while n > 0 {
            n -= 1;
            let node = &self.nodes[open[n] as usize];
            if node.lo.cmpgt(hi).any() || node.hi.cmplt(lo).any() {
                continue;
            }
            if node.n > 0 {
                for i in node.first..node.first + node.n {
                    f(i, &self.tris[i as usize]);
                }
            } else if n + 2 <= open.len() {
                open[n] = node.first;
                open[n + 1] = node.first + 1;
                n += 2;
            }
        }
    }

    /// The deepest contact of the line `a`-`b`, `ra` thick at `a` and `rb` at `b`, with `parts`,
    /// looking as far as `reach` beyond its skin (so that "how far off" is known up to there).
    pub fn capsule(&self, a: Vec3, b: Vec3, ra: f32, rb: f32, parts: Parts, reach: f32) -> Option<Contact> {
        let r = ra.max(rb) + reach;
        let mut best: Option<Contact> = None;
        self.near(a.min(b) - r, a.max(b) + r, |i, t| {
            if !parts.has(t.part) {
                return;
            }
            let (d, s, at) = segment_triangle(a, b, &t.v);
            let mut depth = ra + (rb - ra) * s + t.thick - d;
            if d <= 1e-6 && t.thick == 0.0 {
                // right through a sheet: by as much as the shorter end sticks out beyond
                let n = (t.v[1] - t.v[0]).cross(t.v[2] - t.v[0]).normalize_or_zero();
                depth += (a - at).dot(n).abs().min((b - at).dot(n).abs());
            }
            depth = depth.min(t.most);
            if depth > -reach && best.is_none_or(|c| depth > c.depth) {
                best = Some(Contact { depth, at, tri: i });
            }
        });
        best
    }

    /// The first of `parts` on the way from `a` to `b` (where, and which): what a point of the
    /// skin at `b` has gone through when the middle of its limb is at `a`.
    pub fn crossing(&self, a: Vec3, b: Vec3, parts: Parts) -> Option<Contact> {
        let mut best: Option<(f32, Contact)> = None;
        self.near(a.min(b), a.max(b), |i, t| {
            if !parts.has(t.part) || t.thick > 0.0 {
                return;
            }
            if let Some(s) = crosses(a, b, &t.v) {
                if best.is_none_or(|(k, _)| s < k) {
                    let n = (t.v[1] - t.v[0]).cross(t.v[2] - t.v[0]).normalize_or_zero();
                    let at = a + (b - a) * s;
                    best = Some((s, Contact { depth: (b - at).dot(n).abs().min(t.most), at, tri: i }));
                }
            }
        });
        best.map(|b| b.1)
    }

    /// How far the way from `a` to `b` goes on past a bar of `part` that it meets (m; 0: it meets
    /// none).
    pub fn over_a_bar(&self, a: Vec3, b: Vec3, part: Part) -> f32 {
        let mut far = 0.0f32;
        self.near(a.min(b), a.max(b), |_, t| {
            if t.part == part && t.thick > 0.0 {
                let (d, s, _) = segment_triangle(a, b, &t.v);
                if d < t.thick {
                    far = far.max((b - a).length() * (1.0 - s));
                }
            }
        });
        far
    }

    /// The highest of `parts` under `from`, no more than `down` below it.
    pub fn floor_under(&self, from: Vec3, down: f32, parts: Parts) -> Option<Contact> {
        self.crossing(from, from - Vec3::Z * down, parts)
    }
}

/// Where (0 … 1) the way `a`-`b` goes through a triangle.
fn crosses(a: Vec3, b: Vec3, v: &[Vec3; 3]) -> Option<f32> {
    let d = b - a;
    let (e1, e2) = (v[1] - v[0], v[2] - v[0]);
    let p = d.cross(e2);
    let det = e1.dot(p);
    if det.abs() < 1e-12 {
        return None;
    }
    let inv = 1.0 / det;
    let t = a - v[0];
    let u = t.dot(p) * inv;
    if !(-1e-6..=1.0 + 1e-6).contains(&u) {
        return None;
    }
    let q = t.cross(e1);
    let w = d.dot(q) * inv;
    if w < -1e-6 || u + w > 1.0 + 1e-6 {
        return None;
    }
    let s = e2.dot(q) * inv;
    (0.0..=1.0).contains(&s).then_some(s)
}

/// The nearest point of a triangle.
pub fn point_triangle(p: Vec3, v: &[Vec3; 3]) -> Vec3 {
    let [a, b, c] = *v;
    let (ab, ac, ap) = (b - a, c - a, p - a);
    let (d1, d2) = (ab.dot(ap), ac.dot(ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }
    let bp = p - b;
    let (d3, d4) = (ab.dot(bp), ac.dot(bp));
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return a + ab * (d1 / (d1 - d3).max(1e-12));
    }
    let cp = p - c;
    let (d5, d6) = (ab.dot(cp), ac.dot(cp));
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return a + ac * (d2 / (d2 - d6).max(1e-12));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && d4 - d3 >= 0.0 && d5 - d6 >= 0.0 {
        return b + (c - b) * ((d4 - d3) / ((d4 - d3) + (d5 - d6)).max(1e-12));
    }
    let den = va + vb + vc;
    if den.abs() < 1e-18 {
        // (a sliver without an area)
        return a;
    }
    a + ab * (vb / den) + ac * (vc / den)
}

/// The nearest points of two lines: how far along each (0 … 1) and their distance squared.
fn segment_segment(p1: Vec3, q1: Vec3, p2: Vec3, q2: Vec3) -> (f32, f32, f32) {
    let (d1, d2, r) = (q1 - p1, q2 - p2, p1 - p2);
    let (a, e, f) = (d1.length_squared(), d2.length_squared(), d2.dot(r));
    let (s, t);
    if a <= 1e-12 && e <= 1e-12 {
        (s, t) = (0.0, 0.0);
    } else if a <= 1e-12 {
        (s, t) = (0.0, (f / e).clamp(0.0, 1.0));
    } else {
        let c = d1.dot(r);
        if e <= 1e-12 {
            (s, t) = ((-c / a).clamp(0.0, 1.0), 0.0);
        } else {
            let b = d1.dot(d2);
            let den = a * e - b * b;
            let s0 = if den > 1e-12 { ((b * f - c * e) / den).clamp(0.0, 1.0) } else { 0.0 };
            let t0 = (b * s0 + f) / e;
            if t0 < 0.0 {
                (s, t) = ((-c / a).clamp(0.0, 1.0), 0.0);
            } else if t0 > 1.0 {
                (s, t) = (((b - c) / a).clamp(0.0, 1.0), 1.0);
            } else {
                (s, t) = (s0, t0);
            }
        }
    }
    (s, t, ((p1 + d1 * s) - (p2 + d2 * t)).length_squared())
}

/// How deep two limbs are in each other (m; under 0: that far apart).
pub fn limbs_touch(a: (Vec3, Vec3, f32, f32), b: (Vec3, Vec3, f32, f32)) -> f32 {
    let (s, t, d) = segment_segment(a.0, a.1, b.0, b.1);
    a.2 + (a.3 - a.2) * s + b.2 + (b.3 - b.2) * t - d.sqrt()
}

/// How far a line is from a triangle, how far along the line that is (0 … 1), and the point of
/// the triangle.
pub fn segment_triangle(a: Vec3, b: Vec3, v: &[Vec3; 3]) -> (f32, f32, Vec3) {
    if let Some(s) = crosses(a, b, v) {
        return (0.0, s, a + (b - a) * s);
    }
    let mut best = (f32::MAX, 0.0, a);
    for (s, p) in [(0.0, a), (1.0, b)] {
        let q = point_triangle(p, v);
        let d = q.distance_squared(p);
        if d < best.0 {
            best = (d, s, q);
        }
    }
    for k in 0..3 {
        let (p, q) = (v[k], v[(k + 1) % 3]);
        let (s, t, d) = segment_segment(a, b, p, q);
        if d < best.0 {
            best = (d, s, p + (q - p) * t);
        }
    }
    (best.0.sqrt(), best.1, best.2)
}

/// The triangles of a mesh (as `xf` puts it into the bus's frame) that come into the box
/// `lo..hi`. `shown`: whether a material slot is drawn.
pub fn gather(out: &mut Vec<Tri>, data: &omsi_geometry::MeshData, xf: &Mat4, (lo, hi): (Vec3, Vec3), part: Part, mesh: u32, shown: impl Fn(usize) -> bool) {
    let at: Vec<Vec3> = data.positions.iter().map(|p| xf.transform_point3(*p)).collect();
    let (least, far) = at.iter().fold((Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)), |(a, b), p| (a.min(*p), b.max(*p)));
    let most = if (far - least).max_element() < SMALL { (far - least).min_element().max(0.008) } else { f32::MAX };
    let whole = [(0u32, data.indices.len() as u32, 0u32)];
    let ranges: &[(u32, u32, u32)] = if data.ranges.is_empty() { &whole } else { &data.ranges };
    for &(first, count, slot) in ranges {
        if !shown(slot as usize) {
            continue;
        }
        let end = ((first + count) as usize).min(data.indices.len());
        for t in data.indices[(first as usize).min(end)..end].chunks_exact(3) {
            let (Some(&a), Some(&b), Some(&c)) = (at.get(t[0] as usize), at.get(t[1] as usize), at.get(t[2] as usize)) else { continue };
            if a.max(b).max(c).cmplt(lo).any() || a.min(b).min(c).cmpgt(hi).any() || (b - a).cross(c - a).length_squared() < 1e-16 {
                continue;
            }
            out.push(Tri { v: [a, b, c], part, thick: 0.0, mesh, most });
        }
    }
}

/// The same shapes with far fewer triangles: corners closer than `cell` (m) made one, what has
/// no area left after that taken out, and what lies there twice. Dashboards are modelled down to
/// the screws, and a limb does not care for those.
pub fn thinned(tris: &[Tri], cell: f32) -> Vec<Tri> {
    let mut corners: hashbrown::HashMap<(Part, [i32; 3]), (u32, Vec3)> = hashbrown::HashMap::new();
    let mut seen: hashbrown::HashSet<[u32; 3]> = hashbrown::HashSet::new();
    let mut out = Vec::new();
    for t in tris {
        if t.thick > 0.0 {
            out.push(*t);
            continue;
        }
        let at = t.v.map(|p| {
            let n = corners.len() as u32;
            *corners.entry((t.part, (p / cell).round().to_array().map(|x| x as i32))).or_insert((n, p))
        });
        let mut key = at.map(|c| c.0);
        key.sort_unstable();
        if key[0] != key[1] && key[1] != key[2] && seen.insert(key) {
            out.push(Tri { v: at.map(|c| c.1), ..*t });
        }
    }
    out
}

/// The steering wheel as it stands (bus frame): `up` and `right` in its plane, `axis` towards the
/// driver.
#[derive(Clone, Copy, Debug)]
pub struct Round {
    pub centre: Vec3,
    pub axis: Vec3,
    pub up: Vec3,
    pub right: Vec3,
    pub radius: f32,
    pub tube: f32,
}

/// Rings the inside of a wheel is measured in, from the middle to the rim.
pub const RINGS: usize = 9;

/// How far the spokes and the hub reach along the axis (under and over the rim's plane) at each
/// of [`RINGS`] equal steps from the middle out, from the wheel's own corners.
pub fn wheel_profile(r: &Round, points: impl Iterator<Item = Vec3>) -> [Option<(f32, f32)>; RINGS] {
    let mut out: [Option<(f32, f32)>; RINGS] = [None; RINGS];
    for p in points {
        let d = p - r.centre;
        let h = d.dot(r.axis);
        let far = (d - r.axis * h).length() / (r.radius - r.tube).max(0.01);
        // (the column under it is no part of what turns)
        if far < 1.0 && h > -0.14 {
            let o = &mut out[(far * RINGS as f32) as usize];
            *o = Some(o.map_or((h, h), |(a, b)| (a.min(h), b.max(h))));
        }
    }
    out
}

/// The steering wheel at every angle at once: its rim as a ring as thick as its tube, and what is
/// within it as the shape its spokes sweep.
pub fn wheel_ring(out: &mut Vec<Tri>, r: &Round, inside: &[Option<(f32, f32)>; RINGS]) {
    const N: usize = 28;
    let at = |k: usize, far: f32, h: f32| {
        let (s, c) = (k as f32 / N as f32 * std::f32::consts::TAU).sin_cos();
        r.centre + (r.up * c + r.right * s) * far + r.axis * h
    };
    let step = (r.radius - r.tube) / RINGS as f32;
    for k in 0..N {
        // (a line of the ring: a triangle without an area, as thick as the tube)
        let (a, b) = (at(k, r.radius, 0.0), at(k + 1, r.radius, 0.0));
        out.push(Tri { v: [a, b, b], part: Part::Rim, thick: r.tube, mesh: u32::MAX, most: f32::MAX });
        for (i, own) in inside.iter().enumerate() {
            let Some((lo, hi)) = *own else { continue };
            let (near, far) = (step * i as f32, step * (i + 1) as f32);
            for h in if hi - lo > 0.004 { vec![lo, hi] } else { vec![hi] } {
                let v = [at(k, near, h), at(k, far, h), at(k + 1, far, h), at(k + 1, near, h)];
                out.push(Tri { v: [v[0], v[1], v[2]], part: Part::Hub, thick: 0.0, mesh: u32::MAX, most: f32::MAX });
                if i > 0 {
                    out.push(Tri { v: [v[0], v[2], v[3]], part: Part::Hub, thick: 0.0, mesh: u32::MAX, most: f32::MAX });
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wall(x: f32, part: Part) -> Vec<Tri> {
        let p = |y: f32, z: f32| Vec3::new(x, y, z);
        let t = |v| Tri { v, part, thick: 0.0, mesh: 0, most: f32::MAX };
        vec![t([p(-1.0, -1.0), p(1.0, -1.0), p(1.0, 1.0)]), t([p(-1.0, -1.0), p(1.0, 1.0), p(-1.0, 1.0)])]
    }

    #[test]
    fn a_limb_beside_a_wall_is_as_deep_as_its_thickness_reaches_past_it() {
        let cab = Cab::new(wall(0.1, Part::Fixed));
        let c = |x: f32| cab.capsule(Vec3::new(x, -0.2, 0.0), Vec3::new(x, 0.2, 0.1), 0.05, 0.05, Parts::ALL, 0.2).unwrap();
        assert!((c(0.0).depth + 0.05).abs() < 1e-5, "{:?}", c(0.0));
        assert!((c(0.08).depth - 0.03).abs() < 1e-5, "{:?}", c(0.08));
        // out of reach nothing is known
        assert!(cab.capsule(Vec3::new(-1.0, 0.0, 0.0), Vec3::new(-1.0, 0.1, 0.0), 0.05, 0.05, Parts::ALL, 0.2).is_none());
        // a tapered one by its thickness where it is nearest
        let t = cab.capsule(Vec3::ZERO, Vec3::new(0.06, 0.2, 0.0), 0.02, 0.09, Parts::ALL, 0.1).unwrap();
        assert!((t.depth - 0.05).abs() < 1e-4, "{t:?}");
    }

    #[test]
    fn a_limb_through_a_wall_is_deeper_the_further_it_sticks_out() {
        let cab = Cab::new(wall(0.0, Part::Fixed));
        let d = |x: f32| cab.capsule(Vec3::new(-0.3, 0.0, 0.0), Vec3::new(x, 0.0, 0.0), 0.05, 0.05, Parts::ALL, 0.0).unwrap().depth;
        assert!(d(0.02) > 0.06 && d(0.1) > d(0.02) + 0.07, "{} {}", d(0.02), d(0.1));
    }

    #[test]
    fn the_skin_is_through_a_wall_when_the_way_from_the_bone_crosses_it() {
        let cab = Cab::new(wall(0.1, Part::Door));
        let hit = cab.crossing(Vec3::ZERO, Vec3::new(0.13, 0.05, 0.0), Parts::ALL).unwrap();
        assert!((hit.depth - 0.03).abs() < 1e-5, "{hit:?}");
        assert_eq!(cab.tris()[hit.tri as usize].part, Part::Door);
        assert!(cab.crossing(Vec3::ZERO, Vec3::new(0.09, 0.0, 0.0), Parts::ALL).is_none());
        assert!(cab.crossing(Vec3::ZERO, Vec3::new(0.13, 0.0, 0.0), Parts::ALL.without(Part::Door)).is_none());
    }

    #[test]
    fn the_tree_finds_what_looking_at_every_triangle_finds() {
        // a field of little triangles, from a generator of numbers without a pattern
        let mut x = 0x2545_f491u32;
        let mut unit = || {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            (x >> 8) as f32 / (1u32 << 24) as f32
        };
        let mut point = || Vec3::new(unit(), unit(), unit()) * 2.0 - 1.0;
        let tris: Vec<Tri> = (0..700)
            .map(|_| {
                let c = point();
                Tri { v: [c, c + point() * 0.08, c + point() * 0.08], part: Part::Fixed, thick: 0.0, mesh: 0, most: f32::MAX }
            })
            .collect();
        let cab = Cab::new(tris.clone());
        assert_eq!(cab.tris().len(), tris.len());
        for _ in 0..200 {
            let (a, b) = (point(), point());
            let b = a + (b - a) * 0.3;
            let plain = tris.iter().map(|t| 0.06 - segment_triangle(a, b, &t.v).0).fold(f32::MIN, f32::max);
            match cab.capsule(a, b, 0.06, 0.06, Parts::ALL, 0.1) {
                // (what goes right through is deeper than its thickness)
                Some(c) => assert!((c.depth - plain).abs() < 1e-5 || (plain >= 0.0599 && c.depth >= plain - 1e-5), "{} {plain}", c.depth),
                None => assert!(plain <= -0.0999, "missed {plain}"),
            }
            let first = tris.iter().filter_map(|t| crosses(a, b, &t.v)).fold(f32::MAX, f32::min);
            match cab.crossing(a, b, Parts::ALL) {
                Some(c) => assert!((c.at - a).length() - (b - a).length() * first < 1e-5),
                None => assert_eq!(first, f32::MAX),
            }
        }
    }

    #[test]
    fn the_wheel_is_a_ring_a_limb_may_lie_beside() {
        let mut t = Vec::new();
        let round = Round { centre: Vec3::ZERO, axis: Vec3::Z, up: Vec3::Y, right: Vec3::X, radius: 0.25, tube: 0.015 };
        // a hub of 5 cm, 2 cm over the rim, on one spoke 3 cm under it
        let hub = (0..40).map(|k| Vec3::new((k as f32).cos() * 0.04, (k as f32).sin() * 0.04, 0.02));
        let spoke = (0..20).map(|k| Vec3::new(0.012 * k as f32, 0.0, -0.03));
        let inside = wheel_profile(&round, hub.chain(spoke));
        assert_eq!((inside[1], inside[7]), (Some((-0.03, 0.02)), Some((-0.03, -0.03))));
        wheel_ring(&mut t, &round, &inside);
        let cab = Cab::new(t);
        let d = |z: f32| cab.capsule(Vec3::new(-0.4, 0.0, z), Vec3::new(0.4, 0.0, z), 0.05, 0.05, Parts::only(Part::Rim), 0.2).unwrap().depth;
        assert!((d(0.1) + 0.035).abs() < 2e-3, "{}", d(0.1));
        assert!(d(0.05) > 0.012, "{}", d(0.05));
        assert!(cab.capsule(Vec3::new(0.0, 0.0, -0.3), Vec3::new(0.0, 0.0, 0.3), 0.01, 0.01, Parts::only(Part::Hub), 0.0).is_some());
        // over the spokes there is room, at every angle, down to where they are
        let over = |z: f32| cab.capsule(Vec3::new(-0.1, 0.1, z), Vec3::new(0.1, 0.1, z), 0.02, 0.02, Parts::only(Part::Hub), 0.0);
        assert!(over(0.0).is_none() && over(-0.02).is_some());
    }

    #[test]
    fn a_wall_of_thousands_of_triangles_is_as_solid_thinned() {
        // a wall bent into a wave, in triangles of 2 mm
        let p = |i: usize, k: usize| Vec3::new((i as f32 * 0.002 * 8.0).sin() * 0.03, i as f32 * 0.002, k as f32 * 0.002);
        let mut t = Vec::new();
        for i in 0..150 {
            for k in 0..150 {
                for v in [[p(i, k), p(i + 1, k), p(i + 1, k + 1)], [p(i, k), p(i + 1, k + 1), p(i, k + 1)]] {
                    t.push(Tri { v, part: Part::Fixed, thick: 0.0, mesh: 3, most: f32::MAX });
                }
            }
        }
        let thin = thinned(&t, 0.005);
        assert!(thin.len() * 4 < t.len() && thin.len() > 1000, "{} of {}", thin.len(), t.len());
        let (all, thin) = (Cab::new(t), Cab::new(thin));
        for k in 0..20 {
            let y = 0.03 + 0.012 * k as f32;
            let (a, b) = (Vec3::new(0.07, y, 0.05), Vec3::new(0.05, y, 0.25));
            let d = |c: &Cab| c.capsule(a, b, 0.03, 0.03, Parts::ALL, 0.2).unwrap().depth;
            assert!((d(&all) - d(&thin)).abs() < 0.004, "{} {}", d(&all), d(&thin));
            assert!(thin.crossing(Vec3::new(0.1, y, 0.1), Vec3::new(-0.1, y, 0.12), Parts::ALL).is_some());
        }
    }

    #[test]
    fn a_ray_down_finds_the_floor_a_foot_stands_on() {
        let p = |x: f32, y: f32, z: f32| Vec3::new(x, y, z);
        let flat = |z: f32, part| Tri { v: [p(-1.0, -1.0, z), p(1.0, -1.0, z), p(0.0, 1.0, z)], part, thick: 0.0, mesh: 0, most: f32::MAX };
        let cab = Cab::new(vec![flat(0.0, Part::Fixed), flat(0.1, Part::Pedal), flat(0.7, Part::Hub)]);
        let from = p(0.0, 0.0, 0.5);
        assert!((cab.floor_under(from, 1.0, Parts::ALL).unwrap().at.z - 0.1).abs() < 1e-6);
        assert!((cab.floor_under(from, 1.0, Parts::only(Part::Fixed)).unwrap().at.z).abs() < 1e-6);
        assert!(cab.floor_under(from, 0.2, Parts::ALL).is_none());
    }
}

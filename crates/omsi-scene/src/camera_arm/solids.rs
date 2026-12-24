//! The solid scenery close round a point, for the camera that follows the player on foot: a
//! small ball - the camera with its near plane - is swept against the drawn triangles, so that
//! it stops where a wall is seen (not at the box round an L-shaped house) and is as clear of
//! what it goes along as of what it goes towards.

use super::*;
use std::sync::Arc;

/// The solid objects round a place, as of one frame.
#[derive(Default)]
pub struct Solids {
    near: Vec<(Arc<ObjectType>, Blocker, Mat4)>,
}

impl Solids {
    /// What may be met within `reach` of `at`.
    pub fn round(world: &World, at: DVec3, reach: f64) -> Solids {
        let r = DVec3::splat(reach);
        let (lo, hi) = (at - r, at + r);
        let near = world
            .camera_blockers(lo.truncate(), hi.truncate())
            .into_iter()
            .filter(|(ot, b)| {
                // (a metre spare for a tilted object)
                ot.solid_shape().is_some_and(|s| {
                    s.near
                        && b.pos.z + s.lo.z as f64 - 1.0 < hi.z
                        && b.pos.z + s.hi.z as f64 + 1.0 > lo.z
                })
            })
            .map(|(ot, b)| {
                let back = b.xf.inverse();
                (ot, b, back)
            })
            .collect();
        Solids { near }
    }

    /// Whether the map object `key` is one of them (its box says nothing its triangles do not).
    pub fn has(&self, key: i64) -> bool {
        self.near.iter().any(|(_, b, _)| b.key == key)
    }

    /// How far the nearest solid surface is from `at`, at most `max` (m).
    pub fn gap(&self, at: DVec3, max: f64) -> f64 {
        self.near.iter().fold(max, |gap, (ot, b, back)| {
            let at = back.transform_point3((at - b.pos).as_vec3());
            ot.solid_shape().map_or(gap, |s| s.tree(ot).gap(at, gap as f32) as f64)
        })
    }

    /// How far a ball of radius `r` goes from `from` along the unit vector `dir`, at most `len`,
    /// before it touches one of them. Where something is nearer to `from` than `r` the ball is
    /// that much smaller, so that it always has a way out.
    pub fn clear(&self, from: DVec3, dir: DVec3, len: f64, r: f64) -> f64 {
        let own: Vec<_> = self
            .near
            .iter()
            .filter_map(|(ot, b, back)| {
                let shape = ot.solid_shape()?;
                let o = back.transform_point3((from - b.pos).as_vec3());
                let d = back.transform_vector3(dir.as_vec3());
                let room = Vec3::splat(r as f32 + 0.05);
                let (t0, t1) = slab(o, d, shape.lo - room, shape.hi + room)?;
                (t0 <= len as f32 && t1 >= 0.0).then(|| (shape.tree(ot), o, d))
            })
            .collect();
        let gap = own.iter().fold(r as f32, |gap, (tree, o, _)| tree.gap(*o, gap));
        let r = r.min((gap as f64 - 0.005).max(0.01));
        own.iter()
            .fold(len, |free, (tree, o, d)| tree.ball(*o, *d, r, free))
    }
}

impl TriBvh {
    /// The triangles in the leaves that `within` lets through to.
    fn visit(&self, mut within: impl FnMut(&BvhNode) -> bool, mut each: impl FnMut(&[Vec3; 3])) {
        if self.tris.is_empty() {
            return;
        }
        let mut stack = vec![0usize];
        while let Some(i) = stack.pop() {
            let node = &self.nodes[i];
            if !within(node) {
                continue;
            }
            if node.count > 0 {
                self.tris[node.first as usize..(node.first + node.count) as usize]
                    .iter()
                    .for_each(&mut each);
            } else {
                stack.push(node.first as usize);
                stack.push(node.first as usize + 1);
            }
        }
    }

    /// The distance from `p` to the nearest triangle, at most `max`.
    fn gap(&self, p: Vec3, max: f32) -> f32 {
        let best = std::cell::Cell::new(max);
        self.visit(
            |n| (p.clamp(n.lo, n.hi) - p).length() < best.get(),
            |t| best.set(best.get().min((nearest_on(p, t) - p).length())),
        );
        best.get()
    }

    /// How far a ball of radius `r` goes from `o` along the unit vector `d` before it touches
    /// a triangle, at most `max`.
    fn ball(&self, o: Vec3, d: Vec3, r: f64, max: f64) -> f64 {
        let best = std::cell::Cell::new(max);
        let room = Vec3::splat(r as f32 + 1e-3);
        self.visit(
            |n| {
                slab(o, d, n.lo - room, n.hi + room)
                    .is_some_and(|(t0, t1)| t0 as f64 <= best.get() && t1 >= 0.0)
            },
            |t| {
                if let Some(s) = ball_meets(o.as_dvec3(), d.as_dvec3(), r, &t.map(|p| p.as_dvec3())) {
                    best.set(best.get().min(s));
                }
            },
        );
        best.get()
    }
}

/// The point of triangle `t` nearest to `p` (Ericson, Real-Time Collision Detection, 5.1.5).
fn nearest_on(p: Vec3, &[a, b, c]: &[Vec3; 3]) -> Vec3 {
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
        return a + ab * (d1 / (d1 - d3));
    }
    let cp = p - c;
    let (d5, d6) = (ab.dot(cp), ac.dot(cp));
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return a + ac * (d2 / (d2 - d6));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && d4 - d3 >= 0.0 && d5 - d6 >= 0.0 {
        return b + (c - b) * ((d4 - d3) / ((d4 - d3) + (d5 - d6)));
    }
    let sum = va + vb + vc;
    if sum.abs() < 1e-20 {
        return a;
    }
    a + ab * (vb / sum) + ac * (vc / sum)
}

/// How far a ball of radius `r` that does not touch triangle `t` yet goes from `o` along the
/// unit vector `d` until it does.
fn ball_meets(o: DVec3, d: DVec3, r: f64, t: &[DVec3; 3]) -> Option<f64> {
    let [a, b, c] = *t;
    let n = (b - a).cross(c - a);
    if n.length_squared() > 1e-16 {
        // flat on the face ...
        let mut n = n.normalize();
        let mut over = n.dot(o - a);
        if over < 0.0 {
            (n, over) = (-n, -over);
        }
        let towards = -n.dot(d);
        if over >= r && towards <= 0.0 {
            return None;
        }
        if over >= r && towards > 1e-9 {
            let s = (over - r) / towards;
            let p = o + d * s - n * r;
            let inside = |u: DVec3, v: DVec3| (v - u).cross(p - u).dot((b - a).cross(c - a));
            if inside(a, b) >= 0.0 && inside(b, c) >= 0.0 && inside(c, a) >= 0.0 {
                return Some(s);
            }
        }
    }
    // ... or on an edge or a corner
    let mut first: Option<f64> = None;
    let mut meet = |s: f64| {
        if s >= 0.0 && first.is_none_or(|f| s < f) {
            first = Some(s);
        }
    };
    for (p, q) in [(a, b), (b, c), (c, a)] {
        let (e, w) = (q - p, o - p);
        let (ee, ed, ew) = (e.dot(e), e.dot(d), e.dot(w));
        // (across the edge)
        let k = ee - ed * ed;
        if ee > 1e-12 && k > 1e-9 * ee {
            let h = ee * d.dot(w) - ew * ed;
            let j = ee * (w.dot(w) - r * r) - ew * ew;
            let root = h * h - k * j;
            if root >= 0.0 {
                let s = (-h - root.sqrt()) / k;
                if (0.0..=ee).contains(&(ew + s * ed)) {
                    meet(s);
                }
            }
        }
        let h = d.dot(w);
        let root = h * h - (w.dot(w) - r * r);
        if root >= 0.0 {
            meet(-h - root.sqrt());
        }
    }
    first
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A wall of two triangles in the plane y = `y`, from x0 to x1 and 0 to 3 m up.
    fn wall(y: f32, x0: f32, x1: f32) -> [[Vec3; 3]; 2] {
        let (a, b) = (Vec3::new(x0, y, 0.0), Vec3::new(x1, y, 0.0));
        let up = Vec3::Z * 3.0;
        [[a, b, b + up], [a, b + up, a + up]]
    }

    fn way(yaw: f32) -> Vec3 {
        Vec3::new(yaw.to_radians().sin(), yaw.to_radians().cos(), 0.0)
    }

    #[test]
    fn a_ball_stops_its_own_radius_short_of_a_wall() {
        let tree = TriBvh::build(wall(2.0, -20.0, 20.0).to_vec());
        let eye = Vec3::new(0.0, 0.0, 1.6);
        for yaw in [0.0f32, 30.0, -60.0, 80.0] {
            let s = tree.ball(eye, way(yaw), 0.2, 30.0);
            let short = 2.0 - s * (yaw as f64).to_radians().cos();
            assert!((short - 0.2).abs() < 1e-4, "{yaw}: {short}");
        }
        // from the other side as well, and along it as far as asked
        assert!((tree.ball(eye + Vec3::Y * 4.0, -Vec3::Y, 0.2, 30.0) - 1.8).abs() < 1e-4);
        assert_eq!(tree.ball(eye, Vec3::X, 0.2, 30.0), 30.0);
        assert_eq!(tree.ball(eye, -Vec3::Y, 0.2, 30.0), 30.0);
    }

    /// Wherever the ball ends it is its radius from the nearest triangle and no nearer, also at
    /// edges and corners, which a ray (or five) goes past.
    #[test]
    fn the_ball_never_comes_nearer_than_its_radius() {
        let mut tris = Vec::new();
        for t in [wall(2.0, -3.0, 0.4), wall(2.5, 1.0, 1.3), wall(-1.0, 0.5, 4.0)] {
            tris.extend(t);
        }
        // a floor slab over head height
        let (a, b, c) = (Vec3::new(-4.0, -4.0, 2.4), Vec3::new(4.0, -4.0, 2.4), Vec3::new(0.0, 0.5, 2.4));
        tris.push([a, b, c]);
        let tree = TriBvh::build(tris);
        let eye = Vec3::new(0.1, 0.2, 1.6);
        assert!(tree.gap(eye, 5.0) > 0.7);
        for yaw in 0..360 {
            for pitch in [-40.0f32, -10.0, 0.0, 15.0, 50.0] {
                let p = pitch.to_radians();
                let d = way(yaw as f32) * p.cos() + Vec3::Z * p.sin();
                let s = tree.ball(eye, d, 0.2, 5.0);
                let gap = tree.gap(eye + d * s as f32, 5.0);
                assert!(gap > 0.199, "{yaw} {pitch}: {gap} at {s}");
                assert!(s == 5.0 || gap < 0.201, "{yaw} {pitch}: {gap} at {s}");
                // (nothing was gone through on the way)
                for k in 0..50 {
                    let g = tree.gap(eye + d * (s as f32 * k as f32 / 50.0), 1.0);
                    assert!(g > 0.199, "{yaw} {pitch}: {g} at {k}/50 of {s}");
                }
            }
        }
    }
}

//! The mesh deformed: the display's shapes laid over the rest mesh (only where a shape moves
//! something, and only when one has changed), then every vertex carried by its joints. It runs
//! every frame on one thread, so it does as little as it can: most of her is hard parts, whose
//! vertices go with a single joint.

use super::*;

#[derive(Debug, Clone, Default)]
struct Worn {
    /// The rest mesh with the shapes on it.
    pos: Vec<Vec3A>,
    nrm: Vec<Vec3A>,
    /// The shapes' weights that were laid on.
    laid: Vec<f32>,
    /// The vertices any shape moves.
    moved: Vec<u32>,
}

#[derive(Debug, Clone)]
pub(super) struct Skin {
    worn: Vec<Worn>,
}

impl Skin {
    pub fn new(ch: &Character) -> Skin {
        let worn = ch
            .meshes
            .iter()
            .map(|m| {
                let mut moved: Vec<u32> = m
                    .morphs
                    .iter()
                    .flat_map(|s| s.offsets.iter().map(|o| o.0))
                    .filter(|v| (*v as usize) < m.rest.len())
                    .collect();
                moved.sort_unstable();
                moved.dedup();
                Worn {
                    pos: m.rest.clone(),
                    nrm: m.normals.clone(),
                    laid: vec![0.0; m.morphs.len()],
                    moved,
                }
            })
            .collect();
        Skin { worn }
    }

    /// `weights`: per shape of the character (all meshes' in a row); `fold`: how far the cape is
    /// folded away and the point it folds into.
    #[allow(clippy::too_many_arguments)]
    pub fn run(
        &mut self,
        ch: &Character,
        k: usize,
        bones: &[Affine3A],
        weights: &[f32],
        fold: (f32, Vec3),
        out_pos: &mut Vec<Vec3>,
        out_nrm: &mut Vec<Vec3>,
    ) {
        out_pos.clear();
        out_nrm.clear();
        let (Some(m), Some(worn)) = (ch.meshes.get(k), self.worn.get_mut(k)) else {
            return;
        };
        let first: usize = ch.meshes[..k].iter().map(|m| m.morphs.len()).sum();
        worn.wear(m, |s| weights.get(first + s).copied().unwrap_or(0.0));
        let n = m.rest.len();
        out_pos.reserve(n);
        out_nrm.reserve(n);
        for ((p, nr), inf) in worn.pos.iter().zip(&worn.nrm).zip(&m.skin) {
            if inf.n == 1 {
                let b = &bones[inf.joint[0] as usize];
                out_pos.push(b.transform_point3a(*p).into());
                out_nrm.push(b.transform_vector3a(*nr).into());
                continue;
            }
            let (b, w) = (&bones[inf.joint[0] as usize], inf.weight[0]);
            let mut turn = b.matrix3 * w;
            let mut at = b.translation * w;
            for j in 1..inf.n as usize {
                let (b, w) = (&bones[inf.joint[j] as usize], inf.weight[j]);
                turn += b.matrix3 * w;
                at += b.translation * w;
            }
            out_pos.push((turn * *p + at).into());
            out_nrm.push((turn * *nr).normalize_or_zero().into());
        }
        if fold.0 > 0.0 {
            for (p, _) in out_pos.iter_mut().zip(&m.cape).filter(|(_, c)| **c) {
                *p = p.lerp(fold.1, fold.0);
            }
        }
    }
}

impl Worn {
    /// Lay the shapes on afresh, when any has changed by what an eye would see.
    fn wear(&mut self, m: &CharMesh, weight: impl Fn(usize) -> f32) {
        let now = |s: usize| {
            let w = weight(s);
            if w.is_finite() && w > 0.003 {
                w.min(1.0)
            } else {
                0.0
            }
        };
        if (0..self.laid.len())
            .all(|s| (self.laid[s] - now(s)).abs() < 0.002 && (now(s) > 0.0 || self.laid[s] == 0.0))
        {
            return;
        }
        for &v in &self.moved {
            self.pos[v as usize] = m.rest[v as usize];
            self.nrm[v as usize] = m.normals[v as usize];
        }
        for (s, shape) in m.morphs.iter().enumerate() {
            let w = now(s);
            self.laid[s] = w;
            if w > 0.0 {
                for (v, p, n) in &shape.offsets {
                    if let (Some(a), Some(b)) =
                        (self.pos.get_mut(*v as usize), self.nrm.get_mut(*v as usize))
                    {
                        *a += *p * w;
                        *b += *n * w;
                    }
                }
            }
        }
        for &v in &self.moved {
            let n = &mut self.nrm[v as usize];
            *n = n.normalize_or(m.normals[v as usize]);
        }
    }
}

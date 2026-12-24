//! A character at the wheel of any bus, without the game: how she sits in its cab, what of her
//! is in the bus (`OMSI_CHECK_CAB`'s numbers), and pictures of it.
//!
//! usage: cab_fit <content folder> <figure.hum> <out folder> <part of a bus's path>...
//! (the OMSI 2 installation is taken from $OMSI_ROOT)
//! env: VIEWS=<name>,... of left,right,front,back,top,own,lhand,rhand (default all but back); STEER=<deg>
//! the wheel turned by this much; PLAY=<gesture>@<seconds>; NOCHECK=1 pictures alone; QUICK=1 not
//! how she would sit anywhere, only as fitted (a line "TABLE" for each place that is seen);
//! FILM=<gesture>,... a sheet of pictures of each;
//! MOVE=1 one figure is put from bus to bus at last, as those of the traffic are, seen from near
//! and far; CUT=<m> how much nearer than the driver the bus is left out of a picture (0: nothing).
use glam::{Vec2, Vec3};
use omsi_scene::driver::{check, DriverFigure};
use std::path::{Path, PathBuf};
use std::sync::Arc;

struct Print;
impl log::Log for Print {
    fn enabled(&self, m: &log::Metadata) -> bool {
        m.level() <= if std::env::var_os("TRACE").is_some() { log::Level::Trace } else { log::Level::Debug } && m.target().contains("driver") || m.level() <= log::Level::Error
    }
    fn log(&self, r: &log::Record) {
        if self.enabled(r.metadata()) {
            println!("  {}", r.args());
        }
    }
    fn flush(&self) {}
}

struct Picture {
    w: usize,
    h: usize,
    rgb: Vec<[f32; 3]>,
    z: Vec<f32>,
}

struct Eye {
    at: Vec3,
    right: Vec3,
    up: Vec3,
    fwd: Vec3,
    scale: f32,
}

impl Eye {
    fn new(at: Vec3, to: Vec3, fov: f32, h: usize) -> Eye {
        let fwd = (to - at).normalize();
        let right = fwd.cross(if fwd.z.abs() > 0.95 { Vec3::Y } else { Vec3::Z }).normalize();
        Eye { at, right, up: right.cross(fwd), fwd, scale: h as f32 * 0.5 / (fov.to_radians() * 0.5).tan() }
    }
}

impl Picture {
    fn new(w: usize, h: usize) -> Picture {
        Picture { w, h, rgb: vec![[0.62, 0.7, 0.78]; w * h], z: vec![f32::MAX; w * h] }
    }

    fn tri(&mut self, eye: &Eye, p: [Vec3; 3], uv: [Vec2; 3], colour: impl Fn(Vec2) -> Option<[f32; 3]>) {
        let near = 0.05;
        let mut poly: Vec<(Vec3, Vec2)> = Vec::with_capacity(4);
        let q = p.map(|p| {
            let d = p - eye.at;
            Vec3::new(d.dot(eye.right), d.dot(eye.up), d.dot(eye.fwd))
        });
        for i in 0..3 {
            let (a, b) = (q[i], q[(i + 1) % 3]);
            let (ta, tb) = (uv[i], uv[(i + 1) % 3]);
            if a.z >= near {
                poly.push((a, ta));
            }
            if (a.z >= near) != (b.z >= near) {
                let t = (near - a.z) / (b.z - a.z);
                poly.push((a.lerp(b, t), ta.lerp(tb, t)));
            }
        }
        if poly.len() < 3 {
            return;
        }
        let s: Vec<(Vec2, f32, Vec2)> = poly.iter().map(|(p, t)| (Vec2::new(self.w as f32 * 0.5 + p.x / p.z * eye.scale, self.h as f32 * 0.5 - p.y / p.z * eye.scale), 1.0 / p.z, *t / p.z)).collect();
        for k in 1..s.len() - 1 {
            let (a, b, c) = (s[0], s[k], s[k + 1]);
            let area = (b.0 - a.0).perp_dot(c.0 - a.0);
            if area.abs() < 1e-6 {
                continue;
            }
            let lo = a.0.min(b.0).min(c.0).max(Vec2::ZERO);
            let hi = a.0.max(b.0).max(c.0).min(Vec2::new(self.w as f32 - 1.0, self.h as f32 - 1.0));
            if lo.x > hi.x || lo.y > hi.y {
                continue;
            }
            for y in lo.y as usize..=hi.y as usize {
                for x in lo.x as usize..=hi.x as usize {
                    let p = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
                    let u = (b.0 - p).perp_dot(c.0 - p) / area;
                    let v = (c.0 - p).perp_dot(a.0 - p) / area;
                    let w = 1.0 - u - v;
                    if u < 0.0 || v < 0.0 || w < 0.0 {
                        continue;
                    }
                    let iz = a.1 * u + b.1 * v + c.1 * w;
                    let z = 1.0 / iz;
                    let i = y * self.w + x;
                    if z < self.z[i] {
                        if let Some(c) = colour((a.2 * u + b.2 * v + c.2 * w) * z) {
                            self.z[i] = z;
                            self.rgb[i] = c;
                        }
                    }
                }
            }
        }
    }

    fn save(&self, path: &Path) {
        let mut img = image::RgbImage::new(self.w as u32, self.h as u32);
        for (i, p) in img.pixels_mut().enumerate() {
            p.0 = self.rgb[i].map(|c| (c.clamp(0.0, 1.0) * 255.0) as u8);
        }
        if let Err(e) = img.save(path) {
            println!("{}: {e}", path.display());
        }
    }
}

fn texture(dirs: &[PathBuf], name: &str) -> Option<image::RgbaImage> {
    let stem = Path::new(name).file_name()?;
    dirs.iter().map(|d| d.join(stem)).find(|p| p.exists()).and_then(|p| image::open(p).ok()).map(|i| i.to_rgba8())
}

/// What is drawn: the bus round the seat and her.
struct Cabin {
    around: Vec<([Vec3; 3], u8, u32)>,
    /// Her meshes' materials: texture, and nothing where it is not found.
    looks: Vec<Vec<Option<image::RgbaImage>>>,
    ty: Arc<omsi_sim::human::HumanType>,
    hip: Vec3,
    cut: f32,
}

impl Cabin {
    fn draw(&self, view: &str, w: usize, h: usize, skins: &[(Vec<Vec3>, Vec<Vec3>)], marks: &[Vec3]) -> Option<Picture> {
        let (hip, cut) = (self.hip, self.cut);
        let chest = hip + Vec3::new(0.0, 0.12, 0.28);
        let (at, to, fov, cut) = match view {
            "left" => (chest + Vec3::new(-1.5, 0.25, 0.15), chest, 62.0, cut),
            "right" => (chest + Vec3::new(1.5, 0.25, 0.35), chest, 62.0, cut),
            "front" => (chest + Vec3::new(0.25, 1.7, 0.45), chest, 58.0, cut + 0.2),
            "above" => (chest + Vec3::new(0.75, 0.95, 0.75), chest, 60.0, 0.45),
            "back" => (chest + Vec3::new(0.3, -1.5, 0.6), chest, 62.0, cut),
            "top" => (chest + Vec3::new(0.05, 0.1, 1.75), chest, 58.0, 0.75),
            "lhand" => (hip + Vec3::new(-0.45, 0.75, 0.75), hip + Vec3::new(-0.2, 0.5, 0.33), 40.0, 0.0),
            "rhand" => (hip + Vec3::new(0.45, 0.75, 0.75), hip + Vec3::new(0.2, 0.5, 0.33), 40.0, 0.0),
            "own" => (hip + Vec3::new(0.0, 0.12, 0.78), hip + Vec3::new(0.0, 0.75, 0.0), 80.0, 0.0),
            other => {
                println!("no view {other}");
                return None;
            }
        };
        let mut pic = Picture::new(w, h);
        let eye = Eye::new(at, to, fov, pic.h);
        let sun = Vec3::new(-0.4, 0.5, 0.75).normalize();
        let shade = |n: Vec3| 0.45 + 0.35 * n.dot(sun).max(0.0) + 0.3 * n.dot(-eye.fwd).abs();
        for &(t, part, mesh) in &self.around {
            let c = (t[0] + t[1] + t[2]) / 3.0;
            let nearest = t.iter().map(|p| (*p - at).dot(eye.fwd)).fold(f32::MAX, f32::min);
            if cut > 0.0 && (c - at).dot(eye.fwd).min(nearest) < (chest - at).dot(eye.fwd) - cut {
                continue;
            }
            let n = (t[1] - t[0]).cross(t[2] - t[0]).normalize_or_zero();
            let base = match part {
                1 => [0.45, 0.5, 0.75],
                2 => [0.45, 0.62, 0.45],
                3 => [0.25, 0.22, 0.2],
                _ => {
                    let g = 0.5 + 0.22 * ((mesh.wrapping_mul(2654435761) >> 24) as f32 / 255.0);
                    [g * 1.04, g, g * 0.92]
                }
            };
            let s = shade(n);
            pic.tri(&eye, t, [Vec2::ZERO; 3], |_| Some(base.map(|b: f32| b * s)));
        }
        for (k, (pos, nrm)) in skins.iter().enumerate() {
            let m = &self.ty.meshes[k];
            let whole = [(0u32, m.data.indices.len() as u32, 0u32)];
            let ranges: &[(u32, u32, u32)] = if m.data.ranges.is_empty() { &whole } else { &m.data.ranges };
            for &(first, count, slot) in ranges {
                let tex = self.looks[k].get(slot as usize).and_then(|t| t.as_ref());
                for t in m.data.indices[first as usize..(first + count) as usize].chunks_exact(3) {
                    let i = [t[0] as usize, t[1] as usize, t[2] as usize];
                    let n = (nrm[i[0]] + nrm[i[1]] + nrm[i[2]]).normalize_or_zero();
                    // (the shell of the drawn outline is seen from within only)
                    if n.dot(pos[i[0]] - at) > 0.0 {
                        continue;
                    }
                    let s = shade(n);
                    pic.tri(&eye, i.map(|i| pos[i]), i.map(|i| m.data.uvs[i]), |uv| {
                        let c = match tex {
                            Some(t) => {
                                let (w, h) = t.dimensions();
                                let p = t.get_pixel(((uv.x.rem_euclid(1.0) * w as f32) as u32).min(w - 1), ((uv.y.rem_euclid(1.0) * h as f32) as u32).min(h - 1)).0;
                                if p[3] < 100 {
                                    return None;
                                }
                                [p[0] as f32 / 255.0, p[1] as f32 / 255.0, p[2] as f32 / 255.0]
                            }
                            None => [0.9, 0.5, 0.8],
                        };
                        Some(c.map(|c| c * s * 1.15))
                    });
                }
            }
        }
        for m in marks {
            // (where she is in the bus: seen through everything)
            let d = *m - eye.at;
            let z = d.dot(eye.fwd);
            if z > 0.05 {
                let (x, y) = (pic.w as f32 * 0.5 + d.dot(eye.right) / z * eye.scale, pic.h as f32 * 0.5 - d.dot(eye.up) / z * eye.scale);
                for (dx, dy) in (-4..=4).flat_map(|a| (-4..=4).map(move |b| (a, b))) {
                    let (x, y) = (x as i32 + dx, y as i32 + dy);
                    if x >= 0 && y >= 0 && (x as usize) < pic.w && (y as usize) < pic.h && dx * dx + dy * dy <= 17 {
                        let w = pic.w;
                        pic.rgb[y as usize * w + x as usize] = [1.0, 0.1, 0.05];
                    }
                }
            }
        }
        Some(pic)
    }
}

/// Pictures side by side, `across` in a row.
fn sheet(all: &[Picture], across: usize) -> Option<Picture> {
    let one = all.first()?;
    let rows = all.len().div_ceil(across);
    let mut s = Picture::new(one.w * across, one.h * rows);
    for (i, p) in all.iter().enumerate() {
        let (x0, y0) = (i % across * one.w, i / across * one.h);
        for y in 0..one.h {
            let w = s.w;
            s.rgb[(y0 + y) * w + x0..(y0 + y) * w + x0 + one.w - 2].copy_from_slice(&p.rgb[y * one.w..(y + 1) * one.w - 2]);
        }
    }
    Some(s)
}

fn main() {
    log::set_logger(&Print).unwrap();
    log::set_max_level(log::LevelFilter::Trace);
    let a: Vec<String> = std::env::args().collect();
    let env = |n: &str| std::env::var(n).ok().filter(|s| !s.is_empty());
    let content = PathBuf::from(&a[1]);
    let out = PathBuf::from(&a[3]);
    std::fs::create_dir_all(&out).unwrap();
    omsi_cfg::add_content_root(content.clone());
    let root = env("OMSI_ROOT").map(PathBuf::from).unwrap_or(content.clone());
    omsi_cfg::add_content_root(root.clone());
    let hum = omsi_cfg::resolve_path(&content, &a[2]);
    let ty = Arc::new(omsi_sim::human::HumanType::load(&hum).expect("figure"));
    let mut buses = Vec::new();
    let views = env("VIEWS").unwrap_or("left,right,front,top,own".into());
    for want in &a[4..] {
        let bus = if Path::new(want).exists() { PathBuf::from(want) } else { omsi_cfg::resolve_path(&root, want) };
        let short = bus.file_stem().unwrap_or_default().to_string_lossy().replace(' ', "_");
        println!("== {}", bus.display());
        let vt = match omsi_sim::VehicleType::load(&root, &bus) {
            Ok(v) => Arc::new(v),
            Err(e) => {
                println!("cannot load: {e:#}");
                continue;
            }
        };
        let mut v = omsi_sim::VehicleInstance::new(vt.clone(), omsi_sim::VehicleHost::new(Default::default()));
        for _ in 0..30 {
            v.update(1.0 / 30.0);
        }
        let Some(mut f) = DriverFigure::undrawn(&v, ty.clone()) else {
            println!("no driver's seat");
            continue;
        };
        let mut skins = f.posed_in_bus(&v, 1.0 / 30.0);
        let mut marks = Vec::new();
        if env("NOCHECK").is_none() {
            let t = std::time::Instant::now();
            match check(&mut f, &v, env("QUICK").is_none()) {
                Some((_, after)) => {
                    println!("  checked in {:.1} s", t.elapsed().as_secs_f32());
                    for (kind, all) in [("bus", &after.seen), ("her", &after.own)] {
                        for ((phase, limb), d) in all.iter().filter(|(_, d)| d.depth > 0.005) {
                            println!("TABLE\t{}\t{kind}\t{phase:?}\t{}\t{:.1}\t{}\t{}\t{:.2}", vt.def.path.display(), limb.name(), d.depth * 100.0, d.into, d.when, d.at);
                        }
                    }
                    if !after.not_made.is_empty() {
                        println!("NOT CHECKED\t{}\t{}", vt.def.path.display(), after.not_made.join(", "));
                    }
                    marks = after.skin.values().filter(|d| d.depth > 0.01).map(|d| d.at).collect();
                }
                None => println!("NOT CHECKED\t{}\tno character on the seat", vt.def.path.display()),
            }
            skins = f.posed_in_bus(&v, 1.0 / 30.0);
        }
        if let Some(steer) = env("STEER").and_then(|s| s.parse::<f32>().ok()) {
            // (the wheel's variable by hand; its mesh follows with the next update)
            for k in 0..60 {
                v.set_var("Axle_Steering_0_L", steer.to_radians() * (k as f32 / 59.0));
                skins = f.posed_in_bus(&v, 1.0 / 30.0);
            }
        }
        if let Some((g, t)) = env("PLAY").and_then(|p| p.split_once('@').map(|(g, t)| (g.to_string(), t.parse::<f32>().unwrap_or(1.0)))) {
            f.play(&g);
            for _ in 0..(t * 30.0) as usize {
                skins = f.posed_in_bus(&v, 1.0 / 30.0);
            }
        }
        let hip = f.hips();
        let cut = env("CUT").and_then(|c| c.parse::<f32>().ok()).unwrap_or(0.42);
        let dirs = ty.texture_dirs(&root);
        let looks = ty.meshes.iter().map(|m| m.materials.iter().map(|t| texture(&dirs, &t.texture)).collect()).collect();
        let cabin = Cabin { around: f.cab_triangles(&v), looks, ty: ty.clone(), hip, cut };
        for view in views.split(',') {
            if let Some(p) = cabin.draw(view, 1000, 860, if view == "own" { &[] } else { &skins }, &marks) {
                p.save(&out.join(format!("{short}_{view}.png")));
            }
        }
        for film in env("FILM").iter().flat_map(|f| f.split(',')) {
            // a gesture from two sides, a picture every so often
            f.play(film);
            let mut all = [Vec::new(), Vec::new()];
            for k in 0..180 {
                skins = f.posed_in_bus(&v, 1.0 / 30.0);
                if k % 15 == 7 {
                    all[0].extend(cabin.draw("above", 460, 420, &skins, &[]));
                    all[1].extend(cabin.draw("right", 460, 420, &skins, &[]));
                }
            }
            let [mut a, b] = all;
            a.truncate(6);
            a.extend(b.into_iter().take(6));
            if let Some(s) = sheet(&a, 3) {
                s.save(&out.join(format!("{short}_film_{film}.png")));
            }
        }
        buses.push(v);
    }
    if let (Some(_), Some(first)) = (env("MOVE"), buses.first()) {
        println!("== one figure from bus to bus");
        let Some(mut f) = DriverFigure::undrawn(first, ty.clone()) else { return };
        for (k, v) in buses.iter().chain(&buses).chain(&buses).enumerate() {
            let seated = f.attach(v);
            let far = [2.0, 40.0, 400.0][k / buses.len()];
            f.eye = Some(omsi_scene::driver::DriverCar::position(v) + glam::DVec3::new(far, 0.0, 2.0));
            let (mut least, mut most) = (Vec3::MAX, Vec3::MIN);
            for _ in 0..90 {
                for p in f.posed_in_bus(v, 1.0 / 30.0).iter().flat_map(|m| &m.0) {
                    (least, most) = (least.min(*p), most.max(*p));
                }
            }
            println!("  {} seated {seated}, seen from {far} m: she is between {least:.2} and {most:.2}", v.ty.def.path.file_stem().unwrap_or_default().to_string_lossy());
        }
    }
}

//! Turn open brush gestures into ordinary editable surface knots. The strokes
//! choose one local section, never a whole-model plane or a second cut mode.
use super::*;
use std::f32::consts::TAU;

const SAMPLES: usize = 48;
// A hand slips. At most a fifth of the samples may stray from the rim; a jump
// across the model leaves most of its samples far away and is still refused.
const STRAY_SHARE: usize = 5;
// Share of the rim the strokes must really paint. Space between strokes is not.
const MIN_COVER: f32 = 0.14;
// A lone click vouches for this much rim to either side of it.
const CLICK_MM: f32 = 1.;
const NO_LOOP: &str = "No single separating loop; draw farther around the same branch";
// The fast search: plane offsets around the fitted stroke.
const NEAR: [f32; 13] = [
    -1.5, -1.25, -1., -0.75, -0.5, -0.25, 0., 0.25, 0.5, 0.75, 1., 1.25, 1.5,
];
// Recovery, only if nothing above could be seated: step further off, then tilt gently.
const WIDER: [f32; 6] = [-2., 2., -2.75, 2.75, -3.5, 3.5];
const TILTED: [f32; 3] = [-1., 0., 1.];

// Equidistant samples along an open polyline. Pass a repeated endpoint for a
// ring; interpolation then stays on the mesh triangle between two crossings.
fn resample(path: &[Vec3], count: usize) -> Vec<Vec3> {
    let mut lengths = vec![0.];
    for w in path.windows(2) {
        lengths.push(lengths.last().unwrap() + w[0].distance(w[1]));
    }
    let mut out = vec![path[0]];
    for i in 1..count - 1 {
        let at = lengths.last().unwrap() * (i as f32 / (count - 1) as f32);
        let k = lengths.partition_point(|&s| s < at).max(1);
        let t = (at - lengths[k - 1]) / (lengths[k] - lengths[k - 1]).max(1e-10);
        out.push(path[k - 1].lerp(path[k], t));
    }
    out.push(*path.last().unwrap());
    out
}

fn length(path: &[Vec3]) -> f32 {
    path.windows(2).map(|w| w[0].distance(w[1])).sum()
}

// One gesture, without jitter. A click collapses to a single point.
fn clean(points: &[Vec3]) -> Vec<Vec3> {
    let mut path: Vec<Vec3> = vec![];
    for &p in points {
        // Erase short reversals rather than counting the same span twice.
        while path.len() >= 2 {
            let b = path[path.len() - 1];
            let a = path[path.len() - 2];
            if b.distance(p) > 2. || (p - b).dot(b - a) >= -0.75 * b.distance(a) * b.distance(p) {
                break;
            }
            path.pop();
        }
        if path.last().is_none_or(|&q| p.distance(q) >= 0.15) {
            path.push(p);
        }
    }
    path
}

/// Sample every stroke along its own length. Only drawn length counts, so the
/// space between two strokes is never interpolated, measured or filled in.
fn trace(strokes: &[Vec<Vec3>]) -> Result<Vec<Vec<Vec3>>, String> {
    if !strokes.iter().flatten().all(|p| p.is_finite()) {
        return Err("Invalid stroke coordinates".into());
    }
    let paths: Vec<_> = strokes.iter().map(|s| clean(s)).filter(|p| !p.is_empty()).collect();
    let total: f32 = paths.iter().map(|p| length(p)).sum();
    if paths.iter().map(Vec::len).sum::<usize>() < 3 || !total.is_finite() || total < 4. {
        return Err("Stroke too short; trace farther around the joint".into());
    }
    let step = total / (SAMPLES - 1) as f32;
    Ok(paths
        .into_iter()
        .map(|path| match path.len() {
            1 => path,
            _ => {
                let count = (length(&path) / step).round() as usize + 1;
                resample(&path, count.clamp(2, SAMPLES))
            }
        })
        .collect())
}

// Centre, insertion normal and the strokes' main direction along that plane.
fn direction(samples: &[Vec3], view: Vec3) -> Result<(Vec3, Vec3, Vec3), String> {
    let fit = |points: &[Vec3]| {
        let (c, ev, axes) = stroke_pca(points);
        // Nearly straight drags determine a tangent but not a plane. Noise on
        // a flat face must not select the face itself as the cutting plane.
        let face_wobble = ev[1] < ev[2] * 0.08 && axes[0].dot(view).abs() > 0.9;
        let n = if face_wobble || ev[1] < ev[2] * 0.015 || ev[1] < 5. * ev[0] {
            axes[2]
                .cross(view)
                .try_normalize()
                .ok_or("Draw across the visible face")?
        } else {
            axes[0]
        };
        Ok::<_, String>((c, n, axes[2]))
    };
    let (mut c, mut n, mut tangent) = fit(samples)?;
    // Trim what lies far off the plane and refit until nothing more changes: a
    // stray tail or a slip onto another limb drags the first fit sideways. The
    // median judges every sample each round, so good samples are never lost.
    let mut kept = samples.len();
    for _ in 0..4 {
        let mut ranked: Vec<_> = samples.iter().map(|&p| ((p - c).dot(n).abs(), p)).collect();
        ranked.sort_by(|a, b| a.0.total_cmp(&b.0));
        let limit = (3. * ranked[ranked.len() / 2].0).max(0.5);
        ranked.retain(|r| r.0 <= limit);
        if ranked.len() == kept {
            break;
        }
        kept = ranked.len();
        let inliers: Vec<_> = ranked.into_iter().map(|r| r.1).collect();
        (c, n, tangent) = fit(&inliers)?;
    }
    // Same insertion side in either drag direction.
    let axis = (0..3)
        .max_by(|&i, &j| n[i].abs().total_cmp(&n[j].abs()))
        .unwrap();
    if n[axis] < 0. {
        n = -n;
    }
    // The tangent may lean out of the plane when the fit fell back to the view.
    let along = (tangent - n * tangent.dot(n)).try_normalize().unwrap_or(plane_basis(n)[0]);
    Ok((c, n, along))
}

struct Candidate {
    score: f32,
    tol: f32,
    perimeter: f32,
    centroid: Vec3,
    normal: Vec3,
    knots: Vec<Vec3>,
}

// Squared distance from `p` to a closed rim, and the arc length of that point.
fn nearest(ring: &[Vec3], p: Vec3) -> (f32, f32) {
    let (mut best, mut at, mut along) = (f32::MAX, 0., 0.);
    for w in ring.windows(2) {
        let d = w[1] - w[0];
        let t = ((p - w[0]).dot(d) / d.length_squared().max(1e-14)).clamp(0., 1.);
        let dist = p.distance_squared(w[0] + d * t);
        if dist < best {
            (best, at) = (dist, along + d.length() * t);
        }
        along += d.length();
    }
    (best, at)
}

// Length of a union of arcs `(start, length)` on a circle of the given circumference.
fn covered(spans: Vec<(f32, f32)>, circumference: f32) -> f32 {
    let mut flat = vec![];
    for (start, len) in spans {
        let lo = start.rem_euclid(circumference);
        let hi = lo + len.min(circumference);
        flat.push((lo, hi.min(circumference)));
        if hi > circumference {
            flat.push((0., hi - circumference));
        }
    }
    flat.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (mut total, mut end) = (0., 0.);
    for (lo, hi) in flat {
        if hi > end {
            total += hi - lo.max(end);
            end = hi;
        }
    }
    total
}

fn candidate(
    strokes: &[Vec<Vec3>],
    normal: Vec3,
    mut ring: Vec<Vec3>,
    slack: f32,
) -> Option<Candidate> {
    ring.push(ring[0]);
    let perimeter: f32 = ring.windows(2).map(|w| w[0].distance(w[1])).sum();
    if perimeter < 4. || !perimeter.is_finite() {
        return None;
    }
    // A hand wobbles more on a large figure. Scale with the rim, not the camera.
    let base_tol = (0.08 * perimeter / TAU).clamp(2.5, 6.);
    let tol = base_tol + slack;
    let total: usize = strokes.iter().map(Vec::len).sum();
    let (mut stray, mut on, mut error, mut capped) = (0, 0, 0., 0.);
    // Measure proximity on this rim, then what was really painted along it.
    // A jump across a gap or a repeated scribble is not evidence for a section.
    let mut spans = vec![];
    for stroke in strokes {
        let mut at = Vec::with_capacity(stroke.len());
        for &p in stroke {
            let (dist, along) = nearest(&ring, p);
            if dist <= tol * tol {
                (on, error, capped) = (on + 1, error + dist, capped + dist);
                at.push(Some(along));
            } else {
                (stray, capped) = (stray + 1, capped + tol * tol);
                at.push(None);
            }
        }
        if stray > total / STRAY_SHARE {
            return None;
        }
        if let [click] = at[..] {
            spans.extend(click.map(|a| (a - CLICK_MM, 2. * CLICK_MM)));
            continue;
        }
        let (mut advance, mut travel) = (0., 0.);
        for w in at.windows(2) {
            // Only two neighbours both on the rim bound a painted arc.
            let &[Some(a), Some(b)] = w else { continue };
            let step: f32 = (b - a + perimeter * 0.5).rem_euclid(perimeter) - perimeter * 0.5;
            if step.abs() > 0.25 * perimeter {
                continue;
            }
            spans.push((a.min(a + step), step.abs()));
            advance += step;
            travel += step.abs();
        }
        if advance.abs() < travel * 0.75 || advance.abs() > 1.1 * perimeter {
            return None;
        }
    }
    let fit = (error / on.max(1) as f32).sqrt();
    if covered(spans, perimeter) < MIN_COVER * perimeter || fit > 0.64 * base_tol + slack {
        return None;
    }
    let mut knots = resample(&ring, 25);
    knots.pop();
    Some(Candidate {
        score: (capped / total as f32).sqrt(),
        tol: base_tol,
        perimeter,
        centroid: knots.iter().sum::<Vec3>() / knots.len() as f32,
        normal,
        knots,
    })
}

/// The best rim in each slice of one plane family. The same checks apply to
/// every slice: two near-equal rims are never guessed between.
fn sweep(
    m: &Mesh,
    strokes: &[Vec<Vec3>],
    center: Vec3,
    normal: Vec3,
    offsets: &[f32],
    pinch: bool,
    recovering: bool,
) -> Result<Vec<Candidate>, String> {
    let mut slices = vec![];
    for &offset in offsets {
        let d = distances(m, |p| (p - center).dot(normal) - offset);
        let slack = if recovering { offset.abs() } else { 0. };
        let mut matches = vec![];
        let Ok(ring_list) = rings(m, &d) else {
            if recovering {
                slices.push(None);
                continue;
            }
            rings(m, &d)?;
            unreachable!();
        };
        for r in ring_list {
            let q = r.iter().map(|&e| crossing(m, &d, e)).collect();
            matches.extend(candidate(strokes, normal, q, slack));
        }
        matches.sort_by(|a, b| a.score.total_cmp(&b.score));
        if let [a, b, ..] = &matches[..] {
            if b.score - a.score < 0.1 * a.tol {
                if recovering {
                    slices.push(None);
                    continue;
                }
                return Err("Stroke is ambiguous; trace a single branch".into());
            }
        }
        slices.push(matches.into_iter().next());
    }
    if pinch {
        // Reward a genuine local minimum only, not a steady taper. A distant
        // constriction may never win against a close fit to the user's stroke.
        for i in 1..slices.len().saturating_sub(1) {
            if let [Some(a), Some(b), Some(c)] = &mut slices[i - 1..=i + 1] {
                let pinch = a.perimeter.min(c.perimeter) - b.perimeter;
                b.score -= (0.5 * pinch).clamp(0., 0.85);
            }
        }
    }
    Ok(slices.into_iter().flatten().collect())
}

/// Seat the best few rims that stay near the best one. A retry must still cross
/// the same skin, not a neighboring limb. Mesh edges cannot say so: slices a
/// quarter millimetre apart share none on a fine mesh, so use place and size.
fn seat(m: &Mesh, mut found: Vec<Candidate>, tries: usize) -> Result<SurfaceSeam, String> {
    found.sort_by(|a, b| a.score.total_cmp(&b.score));
    let mut failure = NO_LOOP.to_owned();
    let Some(best) = found.first() else {
        return Err(failure);
    };
    let (at, size) = (best.centroid, best.perimeter);
    let reach = (0.35 * size / TAU).max(5.);
    for choice in found
        .iter()
        .filter(|c| c.centroid.distance(at) <= reach && (c.perimeter - size).abs() <= 0.35 * size)
        .take(tries)
    {
        let cut = seam("Manual seam", choice.knots.clone(), choice.normal);
        // A closed loop can still fold the seat on a very fine mesh. Try the
        // next nearby rim here, never move a seam after the user sees it.
        match resolve(m, &cut) {
            Ok((a, b, rim)) => match crate::seam_seat::close_seam(m, a, b, &rim, &cut.spec) {
                Ok(_) => return Ok(cut),
                Err(reason) => failure = format!("No safe seat: {reason}"),
            },
            Err(reason) if !failure.starts_with("No safe seat") => failure = reason,
            Err(_) => (),
        }
    }
    Err(failure)
}

/// Nothing near the stroke could be seated. Step further off the fitted plane,
/// then tilt it a little about the stroke's own direction (which keeps a drawn
/// line on the plane) and across it, gentlest change first.
fn recover(
    m: &Mesh,
    strokes: &[Vec<Vec3>],
    center: Vec3,
    normal: Vec3,
    along: Vec3,
) -> Option<SurfaceSeam> {
    let (u, v) = (along, normal.cross(along));
    let mut stages = vec![vec![(normal, &WIDER[..])]];
    for degrees in [6f32, 12.] {
        let tilts = [u, -u, v, -v].map(|axis| Quat::from_axis_angle(axis, degrees.to_radians()) * normal);
        stages.push(tilts.into_iter().map(|n| (n, &TILTED[..])).collect());
    }
    for stage in stages {
        // A slice that is ambiguous or broken is simply not offered.
        let found: Vec<_> = stage
            .into_iter()
            .filter_map(|(n, offsets)| sweep(m, strokes, center, n, offsets, false, true).ok())
            .flatten()
            .collect();
        if let Ok(cut) = seat(m, found, 3) {
            return Some(cut);
        }
    }
    None
}

/// Complete one or more strokes, keeping only a separating, validated mesh rim.
/// No stroke data or automatic adjustment enters later editing or export.
pub fn surface_seam_from_strokes(
    parts: &[PartMesh],
    strokes: &[Vec<Vec3>],
    view_dir: Vec3,
) -> Result<SurfaceSeam, String> {
    let [source] = parts else {
        return Err("Select one connected body".into());
    };
    let strokes = trace(strokes)?;
    let samples: Vec<_> = strokes.iter().flatten().copied().collect();
    let (center, normal, along) = direction(
        &samples,
        view_dir.try_normalize().ok_or("Invalid view direction")?,
    )?;
    let m = &source.mesh;
    let found = sweep(m, &strokes, center, normal, &NEAR, true, false)?;
    seat(m, found, 4)
        .or_else(|failure| recover(m, &strokes, center, normal, along).ok_or(failure))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coverage_is_a_union_on_a_circle_and_a_gap_is_not_coverage() {
        // Arcs 90..110 (wrapping the start of a 100 mm rim) and 5..15 overlap in 5..10.
        assert!((covered(vec![(90., 20.), (5., 10.)], 100.) - 25.).abs() < 1e-4);
        // Two 2 mm arcs 18 mm apart paint 4 mm, not 22.
        assert!((covered(vec![(10., 2.), (30., 2.)], 100.) - 4.).abs() < 1e-4);
        assert_eq!(covered(vec![], 100.), 0.);
        assert!((covered(vec![(-2., 200.)], 100.) - 100.).abs() < 1e-4);
    }

    #[test]
    fn each_stroke_keeps_its_own_samples_and_a_click_stays_a_click() {
        let line = |x: f32| (0..=10).map(|i| Vec3::new(x + i as f32, 0., 0.)).collect::<Vec<_>>();
        let click = vec![Vec3::new(50., 30., 0.); 3];
        let traced = trace(&[line(0.), click, line(100.)]).unwrap();
        assert_eq!(traced.len(), 3);
        assert_eq!(traced[1], vec![Vec3::new(50., 30., 0.)]);
        for samples in [&traced[0], &traced[2]] {
            assert!(samples.len() > 2);
            assert!(samples.windows(2).all(|w| w[0].distance(w[1]) < 1.));
        }
        // Nothing is invented across the 90 mm gap.
        assert!(traced[0].iter().chain(&traced[2]).all(|p| p.x <= 10. || p.x >= 100.));
        assert!(trace(&[line(0.)[..2].to_vec(), vec![Vec3::X * 40.]]).is_err());
        assert!(trace(&[vec![Vec3::ZERO, Vec3::X, Vec3::Y * f32::NAN]]).is_err());
        // Isolated clicks have no drawn length.
        assert!(trace(&[vec![Vec3::ZERO], vec![Vec3::X * 20.], vec![Vec3::Y * 20.]]).is_err());
    }
}

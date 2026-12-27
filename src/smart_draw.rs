//! Turn an open brush gesture into ordinary editable surface knots. The stroke
//! chooses one local section, never a whole-model plane or a second cut mode.
use super::*;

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

fn trace(points: &[Vec3]) -> Result<Vec<Vec3>, String> {
    if !points.iter().all(|p| p.is_finite()) {
        return Err("Invalid stroke coordinates".into());
    }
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
    let length: f32 = path.windows(2).map(|w| w[0].distance(w[1])).sum();
    if path.len() < 3 || !length.is_finite() || length < 4. {
        return Err("Stroke too short; trace farther around the joint".into());
    }
    Ok(resample(&path, 48))
}

fn direction(samples: &[Vec3], view: Vec3) -> Result<(Vec3, Vec3), String> {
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
        Ok::<_, String>((c, n))
    };
    let (c, n) = fit(samples)?;
    let mut ranked = samples.to_vec();
    ranked.sort_by(|a, b| (*a - c).dot(n).abs().total_cmp(&(*b - c).dot(n).abs()));
    let limit = (3. * (ranked[ranked.len() / 2] - c).dot(n).abs()).max(0.5);
    ranked.retain(|&p| (p - c).dot(n).abs() <= limit);
    let (c, mut n) = fit(&ranked)?;
    // Same insertion side in either drag direction.
    let axis = (0..3)
        .max_by(|&i, &j| n[i].abs().total_cmp(&n[j].abs()))
        .unwrap();
    if n[axis] < 0. {
        n = -n;
    }
    Ok((c, n))
}

struct Candidate {
    score: f32,
    perimeter: f32,
    knots: Vec<Vec3>,
}

fn candidate(samples: &[Vec3], mut ring: Vec<Vec3>) -> Option<Candidate> {
    ring.push(ring[0]);
    let perimeter: f32 = ring.windows(2).map(|w| w[0].distance(w[1])).sum();
    if perimeter < 4. || !perimeter.is_finite() {
        return None;
    }
    // Measure both proximity and ordered coverage on this rim. A jump across
    // a gap or repeated scribble is not evidence for a complete section.
    let mut error = 0.;
    let mut previous = None;
    let mut travel = 0.;
    let mut advance: f32 = 0.;
    for &p in samples {
        let mut best = (f32::MAX, 0.);
        let mut along = 0.;
        for w in ring.windows(2) {
            let d = w[1] - w[0];
            let t = ((p - w[0]).dot(d) / d.length_squared().max(1e-14)).clamp(0., 1.);
            let dist = p.distance_squared(w[0] + d * t);
            if dist < best.0 {
                best = (dist, along + d.length() * t);
            }
            along += d.length();
        }
        if best.0 > 2.5 * 2.5 {
            return None;
        }
        error += best.0;
        if let Some(last) = previous {
            let delta: f32 = best.1 - last;
            let step = (delta + perimeter * 0.5).rem_euclid(perimeter) - perimeter * 0.5;
            advance += step;
            travel += step.abs();
        }
        previous = Some(best.1);
    }
    let coverage = advance.abs() / perimeter;
    let score = (error / samples.len() as f32).sqrt();
    if !(0.14..=1.1).contains(&coverage) || advance.abs() < travel * 0.75 || score > 1.6 {
        return None;
    }
    let mut knots = resample(&ring, 25);
    knots.pop();
    Some(Candidate {
        score,
        perimeter,
        knots,
    })
}

/// Complete one visible stroke, keeping only a separating, validated mesh rim.
/// No stroke data or automatic adjustment enters later editing or export.
pub fn surface_seam_from_stroke(
    parts: &[PartMesh],
    points: &[Vec3],
    view_dir: Vec3,
) -> Result<SurfaceSeam, String> {
    let [source] = parts else {
        return Err("Select one connected body".into());
    };
    let samples = trace(points)?;
    let (center, normal) = direction(
        &samples,
        view_dir.try_normalize().ok_or("Invalid view direction")?,
    )?;
    let m = &source.mesh;
    let mut slices = vec![];
    for i in -6..=6 {
        let offset = i as f32 * 0.25;
        let d = distances(m, |p| (p - center).dot(normal) - offset);
        let mut matches = vec![];
        for r in rings(m, &d)? {
            let q = r.iter().map(|&e| crossing(m, &d, e)).collect();
            if let Some(found) = candidate(&samples, q) {
                matches.push((found, r));
            }
        }
        matches.sort_by(|(a, _), (b, _)| a.score.total_cmp(&b.score));
        if matches.len() > 1 && matches[1].0.score - matches[0].0.score < 0.25 {
            return Err("Stroke is ambiguous; trace a single branch".into());
        }
        slices.push(matches.into_iter().next());
    }
    // Reward a genuine local minimum only, not a steady taper. A distant
    // constriction may never win against a close fit to the user's stroke.
    for i in 1..slices.len() - 1 {
        if let [Some((a, _)), Some((b, _)), Some((c, _))] = &mut slices[i - 1..=i + 1] {
            let pinch = a.perimeter.min(c.perimeter) - b.perimeter;
            b.score -= (0.5 * pinch).clamp(0., 0.85);
        }
    }
    let mut choices: Vec<_> = slices.into_iter().flatten().collect();
    choices.sort_by(|(a, _), (b, _)| a.score.total_cmp(&b.score));
    // A retry must still cross the same skin, not a neighboring limb. On
    // very dense meshes prefer a redraw to guessing across disjoint rims.
    let anchor: HashSet<_> = choices
        .first()
        .into_iter()
        .flat_map(|(_, r)| r.iter().copied())
        .collect();
    let mut failure = "No single separating loop; draw farther around the same branch".to_owned();
    for (choice, _) in choices
        .into_iter()
        .filter(|(_, r)| r.iter().any(|e| anchor.contains(e)))
        .take(4)
    {
        let cut = seam("Manual seam", choice.knots, normal);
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

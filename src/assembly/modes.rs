//! Which contacts hold, slide or let go. The same question is asked for accelerations while the
//! bodies move and for velocities at an impact, so there is one answer to both.

use super::linear;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Mode {
    Open,
    /// Closed without friction.
    Smooth,
    Stick,
    /// Sliding with the sign of the relative velocity.
    Slip(f64),
    /// At rest with friction at its limit, held by the rest of the assembly.
    Limit(f64),
}

/// A relation `row . x = target`, x being the accelerations or the new velocities.
#[derive(Debug, Clone)]
pub struct Row {
    pub row: Vec<f64>,
    pub target: f64,
}

#[derive(Debug, Clone)]
pub struct Touch {
    pub normal: Row,
    /// Absent if there is no friction.
    pub along: Option<Row>,
    pub rest_friction: f64,
    pub slide_friction: f64,
    /// Sign of the sliding velocity if the contact slides already.
    pub sliding: Option<f64>,
}

pub struct Question<'a> {
    pub inverse_mass: &'a [f64],
    /// x without any connection or contact.
    pub free: &'a [f64],
    pub fixed: &'a [Row],
    pub touches: &'a [Touch],
    /// Sizes below which x and the forces count as zero.
    pub small_x: f64,
    pub small_force: f64,
}

#[derive(Debug, Clone, Default)]
pub struct Answer {
    pub x: Vec<f64>,
    pub fixed: Vec<f64>,
    pub normal: Vec<f64>,
    pub along: Vec<f64>,
    /// False if the forces could be shared out in more than one way.
    pub unique: bool,
    /// Largest violation of the relations; not small if they contradict each other.
    pub residual: f64,
}

impl Question<'_> {
    pub fn solve(&self, modes: &[Mode]) -> Answer {
        let mut rows: Vec<&Row> = self.fixed.iter().collect();
        // Direction in which each unknown force pushes; differs from its row for sliding.
        let mut push: Vec<Vec<f64>> = self.fixed.iter().map(|r| r.row.clone()).collect();
        let mut place = Vec::new();
        for (touch, mode) in self.touches.iter().zip(modes) {
            place.push(rows.len());
            match (mode, &touch.along) {
                (Mode::Open, _) => {}
                (Mode::Stick, Some(along)) => {
                    rows.extend([&touch.normal, along]);
                    push.extend([touch.normal.row.clone(), along.row.clone()]);
                }
                (Mode::Slip(s) | Mode::Limit(s), Some(along)) => {
                    let f = -s * self.friction(touch, *mode);
                    rows.push(&touch.normal);
                    push.push(touch.normal.row.iter().zip(&along.row).map(|(n, t)| n + f * t).collect());
                }
                _ => {
                    rows.push(&touch.normal);
                    push.push(touch.normal.row.clone());
                }
            }
        }
        let n = rows.len();
        let dot = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f64>();
        let weighted: Vec<Vec<f64>> =
            rows.iter().map(|r| r.row.iter().zip(self.inverse_mass).map(|(r, m)| r * m).collect()).collect();
        let a: Vec<f64> = (0..n * n).map(|k| dot(&weighted[k / n], &push[k % n])).collect();
        let b: Vec<f64> = rows.iter().map(|r| r.target - dot(&r.row, self.free)).collect();
        let (force, unique) = linear::solve(&a, &b);
        let mut x = self.free.to_vec();
        for (f, p) in force.iter().zip(&push) {
            for ((x, p), m) in x.iter_mut().zip(p).zip(self.inverse_mass) {
                *x += m * p * f;
            }
        }
        let residual = rows.iter().map(|r| (dot(&r.row, &x) - r.target).abs()).fold(0.0, f64::max);
        let (mut normal, mut along) = (Vec::new(), Vec::new());
        for ((touch, mode), at) in self.touches.iter().zip(modes).zip(place) {
            let (f, g) = match mode {
                Mode::Open => (0.0, 0.0),
                Mode::Stick if touch.along.is_some() => (force[at], force[at + 1]),
                Mode::Slip(s) | Mode::Limit(s) => (force[at], -s * self.friction(touch, *mode) * force[at]),
                _ => (force[at], 0.0),
            };
            normal.push(f);
            along.push(g);
        }
        Answer { x, fixed: force[..self.fixed.len()].to_vec(), normal, along, unique, residual }
    }

    fn friction(&self, touch: &Touch, mode: Mode) -> f64 {
        if matches!(mode, Mode::Limit(_)) { touch.rest_friction } else { touch.slide_friction }
    }

    /// How contact `i` should change, with the size of the contradiction; None if it is right.
    fn complaint(&self, i: usize, mode: Mode, a: &Answer) -> Option<(f64, Mode)> {
        let touch = &self.touches[i];
        let speed = |r: &Row| r.row.iter().zip(&a.x).map(|(r, x)| r * x).sum::<f64>() - r.target;
        if mode == Mode::Open {
            let v = speed(&touch.normal);
            return (v < -self.small_x).then(|| (-v / self.small_x, closed(touch)));
        }
        if a.normal[i] < -self.small_force {
            // Letting go comes before any question of friction.
            return Some((-a.normal[i] / self.small_force * 1e6, Mode::Open));
        }
        let along = touch.along.as_ref()?;
        if touch.sliding.is_some() {
            return None;
        }
        let v = speed(along);
        match mode {
            Mode::Stick => {
                let over = a.along[i].abs() - touch.rest_friction * a.normal[i].max(0.0);
                // The other contacts may still hold the body, so it does not slide at once.
                (over > self.small_force).then(|| (over / self.small_force, Mode::Limit(-a.along[i].signum())))
            }
            Mode::Slip(s) if s * v < -self.small_x => Some((-s * v / self.small_x, Mode::Stick)),
            Mode::Slip(s) if v.abs() <= self.small_x => Some((1.0, Mode::Limit(s))),
            Mode::Limit(s) if s * v > self.small_x => Some((s * v / self.small_x, Mode::Slip(s))),
            Mode::Limit(s) if s * v < -self.small_x => Some((-s * v / self.small_x, Mode::Stick)),
            _ => None,
        }
    }

    fn consistent(&self, a: &Answer) -> bool {
        a.residual <= 1e3 * self.small_x
    }

    /// The combination of modes in which every contact obeys its law.
    pub fn answer(&self, guess: Option<&[Mode]>) -> Option<(Vec<Mode>, Answer)> {
        let first = match guess {
            Some(g) => g.to_vec(),
            None => self.touches.iter().map(closed).collect(),
        };
        if let Some(found) = self.improve(first) {
            return Some(found);
        }
        let (guess, relaxed) = self.relax();
        if let Some(found) = self.improve(guess.clone()) {
            return Some(found);
        }
        if let Some(found) = self.everything() {
            return Some(found);
        }
        relaxed.map(|a| (guess, a))
    }

    /// Correct the worst contact until none is left.
    fn improve(&self, mut modes: Vec<Mode>) -> Option<(Vec<Mode>, Answer)> {
        let n = self.touches.len();
        let mut seen: Vec<Vec<Mode>> = Vec::new();
        for _ in 0..40 + 8 * n {
            let a = self.solve(&modes);
            let worst = (0..n)
                .filter_map(|i| self.complaint(i, modes[i], &a).map(|(size, m)| (size, i, m)))
                .max_by(|x, y| x.0.total_cmp(&y.0));
            let Some((_, i, m)) = worst else { return self.consistent(&a).then_some((modes, a)) };
            seen.push(modes.clone());
            modes[i] = m;
            if seen.contains(&modes) {
                return None;
            }
        }
        None
    }

    /// Give each contact in turn the force it needs until all agree (Gauss-Seidel). Finds an
    /// answer with many contacts too; None in place of it if the forces do not settle.
    fn relax(&self) -> (Vec<Mode>, Option<Answer>) {
        let dot = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f64>();
        let within = |free: &[f64], still: bool| {
            let fixed: Vec<Row> = self
                .fixed
                .iter()
                .map(|r| Row { row: r.row.clone(), target: if still { 0.0 } else { r.target } })
                .collect();
            Question { free, fixed: &fixed, touches: &[], ..*self }.solve(&[]).x
        };
        // What a unit force along each row does, the connections included.
        let response = |r: &Row| {
            let free: Vec<f64> = r.row.iter().zip(self.inverse_mass).map(|(r, m)| r * m).collect();
            within(&free, true)
        };
        let touches: Vec<_> = self
            .touches
            .iter()
            .map(|t| (t, response(&t.normal), t.along.as_ref().map(|a| (a, response(a)))))
            .collect();
        let mut x = within(self.free, false);
        let mut force = vec![(0.0f64, 0.0f64); touches.len()];
        let mut settled = false;
        for _ in 0..3000 {
            let mut change = 0.0f64;
            for ((t, by_normal, along), (p, g)) in touches.iter().zip(&mut force) {
                let mut push = |x: &mut [f64], d: f64, response: &[f64]| {
                    for (x, r) in x.iter_mut().zip(response) {
                        *x += d * r;
                    }
                    change = change.max(d.abs());
                };
                let give = dot(&t.normal.row, by_normal);
                if give > 0.0 {
                    let new = (*p - (dot(&t.normal.row, &x) - t.normal.target) / give).max(0.0);
                    push(&mut x, new - *p, by_normal);
                    *p = new;
                }
                let Some((along, by_along)) = along else { continue };
                let give = dot(&along.row, by_along);
                if give > 0.0 {
                    let slip = dot(&along.row, &x) - along.target;
                    let new = match t.sliding {
                        Some(s) => -s * t.slide_friction * *p,
                        None => {
                            let hold = *g - slip / give;
                            let most = if hold.abs() > t.rest_friction * *p { t.slide_friction * *p } else { t.rest_friction * *p };
                            hold.clamp(-most, most)
                        }
                    };
                    push(&mut x, new - *g, by_along);
                    *g = new;
                }
            }
            if change <= 0.01 * self.small_force {
                settled = true;
                break;
            }
        }
        let modes = touches
            .iter()
            .zip(&force)
            .map(|((t, _, along), (p, g))| {
                if *p <= self.small_force {
                    let away = dot(&t.normal.row, &x) - t.normal.target > self.small_x;
                    return if away { Mode::Open } else { closed(t) };
                }
                let Some((along, _)) = along else { return Mode::Smooth };
                if let Some(s) = t.sliding {
                    return Mode::Slip(s);
                }
                let slip = dot(&along.row, &x) - along.target;
                if slip.abs() > self.small_x {
                    Mode::Slip(slip.signum())
                } else if g.abs() >= t.rest_friction * p - self.small_force {
                    Mode::Limit(-g.signum())
                } else {
                    Mode::Stick
                }
            })
            .collect();
        if !settled {
            return (modes, None);
        }
        // The forces in the connections follow from the rest.
        let mut free = self.free.to_vec();
        for (t, (p, g)) in self.touches.iter().zip(&force) {
            for (k, f) in free.iter_mut().enumerate() {
                let along = t.along.as_ref().map_or(0.0, |a| a.row[k]);
                *f += self.inverse_mass[k] * (p * t.normal.row[k] + g * along);
            }
        }
        let rest = Question { free: &free, touches: &[], ..*self }.solve(&[]);
        let (normal, along) = force.into_iter().unzip();
        let answer = Answer { normal, along, unique: false, ..rest };
        (modes, self.consistent(&answer).then_some(answer))
    }

    /// Try every combination, holding before sliding before letting go.
    fn everything(&self) -> Option<(Vec<Mode>, Answer)> {
        let n = self.touches.len();
        let choices: Vec<Vec<Mode>> = self
            .touches
            .iter()
            .map(|t| match (&t.along, t.sliding) {
                (None, _) => vec![Mode::Smooth, Mode::Open],
                (_, Some(s)) => vec![Mode::Slip(s), Mode::Open],
                _ => vec![
                    Mode::Stick,
                    Mode::Limit(1.0),
                    Mode::Limit(-1.0),
                    Mode::Slip(1.0),
                    Mode::Slip(-1.0),
                    Mode::Open,
                ],
            })
            .collect();
        let count = choices.iter().try_fold(1usize, |p, c| p.checked_mul(c.len()))?;
        if count > 10_000 {
            return None;
        }
        (0..count).find_map(|mut k| {
            let modes: Vec<Mode> = choices
                .iter()
                .map(|c| {
                    let m = c[k % c.len()];
                    k /= c.len();
                    m
                })
                .collect();
            let a = self.solve(&modes);
            let right = self.consistent(&a) && (0..n).all(|i| self.complaint(i, modes[i], &a).is_none());
            right.then_some((modes, a))
        })
    }
}

fn closed(t: &Touch) -> Mode {
    match (&t.along, t.sliding) {
        (None, _) => Mode::Smooth,
        (_, Some(s)) => Mode::Slip(s),
        _ => Mode::Stick,
    }
}

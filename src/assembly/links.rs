//! Relations between bodies. Each is defined by the rate at which it is violated, a function
//! linear in the velocities; everything else the solver needs follows from that function.

use super::geometry::{carried, direction, place, point, Dual, Real, V};

/// A point fixed in a body.
#[derive(Debug, Clone, Copy)]
pub struct Anchor {
    pub body: usize,
    pub at: V,
}

/// One end or bend of a rope.
#[derive(Debug, Clone, Copy)]
pub enum Node {
    Point(Anchor),
    /// Wound on a disc: `sense` is +1 if turning the disc counter-clockwise winds the rope in.
    Wound { body: usize, radius: f64, sense: f64, start: f64 },
}

#[derive(Debug, Clone)]
pub enum Link {
    /// Two points stay together, in x (`axis` 0) or y (1).
    Together { a: Anchor, b: Anchor, axis: usize },
    Distance { a: Anchor, b: Anchor, length: f64 },
    /// Unused length of a rope; the rope is tight at 0.
    Slack { path: Vec<Node>, length: f64 },
    /// Fixed relation between angles, or a relative angular velocity.
    Angles { a: usize, b: usize, ca: f64, cb: f64, offset: f64, speed: f64 },
    /// Point `a` stays on a line fixed in the body of `on`; `normal` in the frame of that body.
    Line { a: Anchor, on: Anchor, normal: V },
    /// Gap between a round corner or disc and a flat side.
    GapSide { round: Anchor, radius: f64, side: Anchor, normal: V },
    /// Gap between two round corners or discs.
    GapRound { a: Anchor, ra: f64, b: Anchor, rb: f64 },
    /// Relative velocity of the touching surfaces, along the surface.
    SlipSide { round: Anchor, radius: f64, side: Anchor, normal: V },
    SlipRound { a: Anchor, ra: f64, b: Anchor, rb: f64 },
}

/// Where a rope leaves a disc towards `e`, and its direction there.
fn tangent<T: Real>(centre: V<T>, radius: f64, sense: f64, e: V<T>) -> (V<T>, V<T>, T) {
    let d = e - centre;
    let dist = d.norm();
    let r = T::of(radius);
    let free = (dist * dist - r * r).sqrt();
    let unit = d.times(T::of(1.0) / dist);
    let (cos, sin) = (r / dist, free / dist);
    let n = unit.times(cos) + unit.left().times(sin * T::of(sense));
    let start = centre + n.times(r);
    (start, (e - start).times(T::of(1.0) / free), free)
}

fn wrap(a: f64) -> f64 {
    let turn = 2.0 * std::f64::consts::PI;
    a - turn * (a / turn).round()
}

/// Angle at which a rope leaves a disc towards `e`.
pub fn departure(centre: V, radius: f64, sense: f64, e: V) -> f64 {
    let d = e - centre;
    d.y.atan2(d.x) + sense * (radius / d.norm()).min(1.0).acos()
}

impl Link {
    pub fn bodies(&self) -> Vec<usize> {
        let mut all = match self {
            Link::Together { a, b, .. } | Link::Distance { a, b, .. } => vec![a.body, b.body],
            Link::Slack { path, .. } => path
                .iter()
                .map(|n| match n {
                    Node::Point(a) => a.body,
                    Node::Wound { body, .. } => *body,
                })
                .collect(),
            Link::Angles { a, b, .. } => vec![*a, *b],
            Link::Line { a, on, .. } => vec![a.body, on.body],
            Link::GapSide { round, side, .. } | Link::SlipSide { round, side, .. } => vec![round.body, side.body],
            Link::GapRound { a, b, .. } | Link::SlipRound { a, b, .. } => vec![a.body, b.body],
        };
        all.sort_unstable();
        all.dedup();
        all
    }

    /// Rate of change of [`Link::value`], without the part of a motor that depends on time only.
    pub fn rate<T: Real>(&self, q: &[T], u: &[T]) -> T {
        match self {
            Link::Together { a, b, axis } => {
                let d = point(q, u, a.body, a.at).1 - point(q, u, b.body, b.at).1;
                if *axis == 0 { d.x } else { d.y }
            }
            Link::Distance { a, b, .. } => {
                let ((pa, va), (pb, vb)) = (point(q, u, a.body, a.at), point(q, u, b.body, b.at));
                let d = pa - pb;
                d.dot(va - vb) / d.norm()
            }
            Link::Slack { path, .. } => {
                // A wound end is seen from its neighbour, which is a point.
                let place = |i: usize| match path[i] {
                    Node::Point(a) => Some(point(q, u, a.body, a.at)),
                    Node::Wound { .. } => None,
                };
                let mut sum = T::of(0.0);
                for i in 1..path.len() {
                    sum = sum
                        + match (place(i - 1), place(i)) {
                            (Some((pa, va)), Some((pb, vb))) => {
                                let d = pb - pa;
                                d.dot(vb - va) / d.norm()
                            }
                            (None, Some(p)) => self.winding(q, u, i - 1, p),
                            (Some(p), None) => self.winding(q, u, i, p),
                            (None, None) => T::of(0.0),
                        };
                }
                -sum
            }
            Link::Angles { a, b, ca, cb, .. } => {
                T::of(*ca) * u[3 * a + 2] + T::of(*cb) * u[3 * b + 2]
            }
            Link::Line { a, on, normal } => {
                let (p, va) = point(q, u, a.body, a.at);
                direction(q, on.body, *normal).dot(va - carried(q, u, on.body, p))
            }
            Link::GapSide { .. } | Link::GapRound { .. } => {
                let (n, speed) = self.touch(q, u);
                n.dot(speed)
            }
            Link::SlipSide { .. } | Link::SlipRound { .. } => {
                let (n, speed) = self.touch(q, u);
                -n.left().dot(speed)
            }
        }
    }

    /// Normal, and velocity of the first surface relative to the second where they touch.
    fn touch<T: Real>(&self, q: &[T], u: &[T]) -> (V<T>, V<T>) {
        match self {
            Link::GapSide { round, radius, side, normal } | Link::SlipSide { round, radius, side, normal } => {
                let n = direction(q, side.body, *normal);
                let p = point(q, u, round.body, round.at).0 - n.times(T::of(*radius));
                (n, carried(q, u, round.body, p) - carried(q, u, side.body, p))
            }
            Link::GapRound { a, ra, b, rb } | Link::SlipRound { a, ra, b, rb } => {
                let (pa, pb) = (point(q, u, a.body, a.at).0, point(q, u, b.body, b.at).0);
                let d = pa - pb;
                let n = d.times(T::of(1.0) / d.norm());
                let p = pb + n.times(T::of(rb / (ra + rb)) * d.norm());
                (n, carried(q, u, a.body, p) - carried(q, u, b.body, p))
            }
            _ => unreachable!("only contacts touch"),
        }
    }

    fn winding<T: Real>(&self, q: &[T], u: &[T], i: usize, (e, speed): (V<T>, V<T>)) -> T {
        let Link::Slack { path, .. } = self else { return T::of(0.0) };
        let Node::Wound { body, radius, sense, .. } = path[i] else { return T::of(0.0) };
        let centre = V { x: q[3 * body], y: q[3 * body + 1] };
        let (start, along, _) = tangent(centre, radius, sense, e);
        along.dot(speed - carried(q, u, body, start))
    }

    /// How far the relation is from being met; for ropes and gaps, the room that is left.
    pub fn value(&self, q: &[f64], t: f64) -> f64 {
        match self {
            Link::Together { a, b, axis } => {
                let d = place(q, a.body, a.at) - place(q, b.body, b.at);
                if *axis == 0 { d.x } else { d.y }
            }
            Link::Distance { a, b, length } => {
                (place(q, a.body, a.at) - place(q, b.body, b.at)).norm() - length
            }
            Link::Slack { length, .. } => length - self.path_length(q),
            Link::Angles { a, b, ca, cb, offset, speed } => {
                ca * q[3 * a + 2] + cb * q[3 * b + 2] - offset - speed * t
            }
            Link::Line { a, on, normal } => {
                let d = place(q, a.body, a.at) - place(q, on.body, on.at);
                normal.turned(q[3 * on.body + 2]).dot(d)
            }
            Link::GapSide { round, radius, side, normal } | Link::SlipSide { round, radius, side, normal } => {
                let d = place(q, round.body, round.at) - place(q, side.body, side.at);
                normal.turned(q[3 * side.body + 2]).dot(d) - radius
            }
            Link::GapRound { a, ra, b, rb } | Link::SlipRound { a, ra, b, rb } => {
                (place(q, a.body, a.at) - place(q, b.body, b.at)).norm() - ra - rb
            }
        }
    }

    /// Length of a rope along its path, the part wound on a disc counted from its start.
    pub fn path_length(&self, q: &[f64]) -> f64 {
        let Link::Slack { path, .. } = self else { return 0.0 };
        let mut sum = 0.0;
        for i in 1..path.len() {
            sum += match (path[i - 1], path[i]) {
                (Node::Point(a), Node::Point(b)) => (place(q, a.body, a.at) - place(q, b.body, b.at)).norm(),
                (Node::Wound { body, radius, sense, start }, Node::Point(e))
                | (Node::Point(e), Node::Wound { body, radius, sense, start }) => {
                    let (centre, e) = (super::geometry::v(q[3 * body], q[3 * body + 1]), place(q, e.body, e.at));
                    let free = ((e - centre).dot(e - centre) - radius * radius).max(0.0).sqrt();
                    let turned = q[3 * body + 2] - wrap(departure(centre, radius, sense, e) - start);
                    free + sense * radius * turned
                }
                _ => 0.0,
            };
        }
        sum
    }

    /// Length of the shortest straight piece of a rope.
    pub fn shortest_piece(&self, q: &[f64]) -> f64 {
        let Link::Slack { path, .. } = self else { return f64::MAX };
        let piece = |p: &[Node]| match (p[0], p[1]) {
            (Node::Point(a), Node::Point(b)) => (place(q, a.body, a.at) - place(q, b.body, b.at)).norm(),
            (Node::Wound { body, radius, .. }, Node::Point(e)) | (Node::Point(e), Node::Wound { body, radius, .. }) => {
                let d = place(q, e.body, e.at) - super::geometry::v(q[3 * body], q[3 * body + 1]);
                (d.dot(d) - radius * radius).max(0.0).sqrt()
            }
            _ => f64::MAX,
        };
        path.windows(2).map(piece).fold(f64::MAX, f64::min)
    }

    /// Velocity the relation must have because of a motor.
    pub fn drive(&self) -> f64 {
        if let Link::Angles { speed, .. } = self { *speed } else { 0.0 }
    }

    /// Partial derivatives of the rate by the velocities.
    pub fn jacobian(&self, q: &[f64]) -> Vec<f64> {
        let mut row = vec![0.0; q.len()];
        let mut u = vec![0.0; q.len()];
        for b in self.bodies() {
            for k in 3 * b..3 * b + 3 {
                u[k] = 1.0;
                row[k] = self.rate(q, &u);
                u[k] = 0.0;
            }
        }
        row
    }

    /// Part of the second derivative that remains when nothing accelerates.
    pub fn bias(&self, q: &[f64], u: &[f64]) -> f64 {
        let dq: Vec<Dual> = q.iter().zip(u).map(|(q, u)| Dual(*q, *u)).collect();
        let du: Vec<Dual> = u.iter().map(|u| Dual(*u, 0.0)).collect();
        self.rate(&dq, &du).1
    }
}

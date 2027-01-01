//! Plane vectors over ordinary and dual numbers.

use std::ops::{Add, Div, Mul, Neg, Sub};

pub trait Real:
    Copy + Add<Output = Self> + Sub<Output = Self> + Mul<Output = Self> + Div<Output = Self> + Neg<Output = Self>
{
    fn of(x: f64) -> Self;
    fn sqrt(self) -> Self;
    fn sin(self) -> Self;
    fn cos(self) -> Self;
}

impl Real for f64 {
    fn of(x: f64) -> f64 {
        x
    }
    fn sqrt(self) -> f64 {
        f64::sqrt(self)
    }
    fn sin(self) -> f64 {
        f64::sin(self)
    }
    fn cos(self) -> f64 {
        f64::cos(self)
    }
}

/// A value and its derivative along the motion.
#[derive(Debug, Clone, Copy)]
pub struct Dual(pub f64, pub f64);

impl Add for Dual {
    type Output = Dual;
    fn add(self, o: Dual) -> Dual {
        Dual(self.0 + o.0, self.1 + o.1)
    }
}
impl Sub for Dual {
    type Output = Dual;
    fn sub(self, o: Dual) -> Dual {
        Dual(self.0 - o.0, self.1 - o.1)
    }
}
impl Mul for Dual {
    type Output = Dual;
    fn mul(self, o: Dual) -> Dual {
        Dual(self.0 * o.0, self.1 * o.0 + self.0 * o.1)
    }
}
impl Div for Dual {
    type Output = Dual;
    fn div(self, o: Dual) -> Dual {
        Dual(self.0 / o.0, (self.1 * o.0 - self.0 * o.1) / (o.0 * o.0))
    }
}
impl Neg for Dual {
    type Output = Dual;
    fn neg(self) -> Dual {
        Dual(-self.0, -self.1)
    }
}
impl Real for Dual {
    fn of(x: f64) -> Dual {
        Dual(x, 0.0)
    }
    fn sqrt(self) -> Dual {
        let r = self.0.sqrt();
        Dual(r, self.1 / (2.0 * r))
    }
    fn sin(self) -> Dual {
        Dual(self.0.sin(), self.1 * self.0.cos())
    }
    fn cos(self) -> Dual {
        Dual(self.0.cos(), -self.1 * self.0.sin())
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct V<T = f64> {
    pub x: T,
    pub y: T,
}

pub const fn v(x: f64, y: f64) -> V {
    V { x, y }
}

impl<T: Real> V<T> {
    pub fn dot(self, o: V<T>) -> T {
        self.x * o.x + self.y * o.y
    }
    pub fn norm(self) -> T {
        self.dot(self).sqrt()
    }
    /// Turned a quarter counter-clockwise.
    pub fn left(self) -> V<T> {
        V { x: -self.y, y: self.x }
    }
    pub fn times(self, s: T) -> V<T> {
        V { x: self.x * s, y: self.y * s }
    }
}
impl V {
    pub fn cross(self, o: V) -> f64 {
        self.x * o.y - self.y * o.x
    }
    pub fn turned(self, angle: f64) -> V {
        let (s, c) = angle.sin_cos();
        v(self.x * c - self.y * s, self.x * s + self.y * c)
    }
}
impl<T: Real> Add for V<T> {
    type Output = V<T>;
    fn add(self, o: V<T>) -> V<T> {
        V { x: self.x + o.x, y: self.y + o.y }
    }
}
impl<T: Real> Sub for V<T> {
    type Output = V<T>;
    fn sub(self, o: V<T>) -> V<T> {
        V { x: self.x - o.x, y: self.y - o.y }
    }
}

/// Position and velocity of a point of body `b` given in its own frame. The state lists x, y and
/// angle of every body.
pub fn point<T: Real>(q: &[T], u: &[T], b: usize, local: V) -> (V<T>, V<T>) {
    let (s, c) = (q[3 * b + 2].sin(), q[3 * b + 2].cos());
    let (lx, ly) = (T::of(local.x), T::of(local.y));
    let arm = V { x: c * lx - s * ly, y: s * lx + c * ly };
    let centre = V { x: q[3 * b], y: q[3 * b + 1] };
    let speed = V { x: u[3 * b], y: u[3 * b + 1] };
    (centre + arm, speed + arm.left().times(u[3 * b + 2]))
}

pub fn place(q: &[f64], b: usize, local: V) -> V {
    v(q[3 * b], q[3 * b + 1]) + local.turned(q[3 * b + 2])
}

/// Velocity of the material point of body `b` that is at the place `p` now.
pub fn carried<T: Real>(q: &[T], u: &[T], b: usize, p: V<T>) -> V<T> {
    let arm = p - V { x: q[3 * b], y: q[3 * b + 1] };
    V { x: u[3 * b], y: u[3 * b + 1] } + arm.left().times(u[3 * b + 2])
}

/// Direction of body `b`'s own direction `d` in space.
pub fn direction<T: Real>(q: &[T], b: usize, d: V) -> V<T> {
    let (s, c) = (q[3 * b + 2].sin(), q[3 * b + 2].cos());
    let (x, y) = (T::of(d.x), T::of(d.y));
    V { x: c * x - s * y, y: s * x + c * y }
}

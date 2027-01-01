//! The common dictionary: every quantity has one name, one unit and one sign convention, and all
//! cores use it that way. A test holds every core against this list.
//!
//! Axes: x to the right, y up, z towards the viewer; angles counter-clockwise from the x axis
//! unless the entry says otherwise. Forces are positive as given in the entry.

use serde::Serialize;

#[derive(Debug, Clone, Copy, Serialize)]
pub struct Quantity {
    pub name: &'static str,
    pub unit: &'static str,
    /// What it is, and which way is positive.
    pub meaning: &'static str,
}

macro_rules! quantities {
    ($($name:literal, $unit:literal, $meaning:literal;)*) => {
        &[$(Quantity { name: $name, unit: $unit, meaning: $meaning },)*]
    };
}

#[rustfmt::skip]
pub const QUANTITIES: &[Quantity] = quantities![
    "t", "s", "time since the start of the run";
    "x", "m", "horizontal position, positive to the right";
    "y", "m", "vertical position, positive upwards";
    "height", "m", "height above the ground or reference level, positive upwards";
    "length", "m", "length, never negative";
    "distance", "m", "separation of two points, never negative";
    "radius", "m", "radius, never negative";
    "angle", "rad", "angle, counter-clockwise; of a slope or launch, above the horizontal";
    "speed", "m/s", "magnitude of the velocity; as an initial value, along the stated direction";
    "vx", "m/s", "horizontal velocity, positive to the right";
    "vy", "m/s", "vertical velocity, positive upwards";
    "omega", "rad/s", "angular velocity, counter-clockwise";
    "gravity", "m/s^2", "magnitude of the gravitational acceleration, which points downwards";
    "mass", "kg", "mass, greater than 0";
    "inertia", "kg m^2", "moment of inertia about the centre of mass";
    "force", "N", "force; along a connection, positive if it pulls its ends together";
    "tension", "N", "pull of a rope, rod or spring on its ends; negative means push";
    "normal", "N", "contact force perpendicular to the surface, never negative";
    "friction", "N", "contact force along the surface on the first body, positive along the surface";
    "torque", "N m", "torque, counter-clockwise";
    "stiffness", "N/m", "force per unit of stretch";
    "damping", "kg/s", "force per unit of speed";
    "damping_rate", "1/s", "relative loss of velocity per unit of time";
    "static_friction", "1", "largest friction at rest divided by the normal force";
    "kinetic_friction", "1", "friction while sliding divided by the normal force";
    "restitution", "1", "speed after an impact divided by the speed before, 0 to 1";
    "drag_coefficient", "1", "drag force divided by dynamic pressure and area";
    "area", "m^2", "area";
    "density", "kg/m^3", "mass per volume";
    "kinetic", "J", "kinetic energy";
    "potential", "J", "potential energy, also of electric and magnetic fields, zero at the start of a run or as the core states";
    "heat", "J", "mechanical or electric energy turned into heat since the start, never decreasing";
    "supplied", "J", "energy fed in by outside forces, motors and electric sources since the start";
    "energy", "J", "energy";
    "frequency", "rad/s", "angular frequency; where a value is written in Hz it counts cycles and is converted";
    "period", "s", "duration of one cycle";
    "temperature", "K", "absolute temperature";
    "pressure", "Pa", "absolute pressure";
    "flow", "m^3/s", "volume per unit of time";
    "voltage", "V", "electric potential difference";
    "current", "A", "electric current, in the direction of positive charge";
    "charge", "C", "electric charge";
    "power", "W", "energy per unit of time; of a part, what it takes in from the rest";
    "resistance", "ohm", "voltage per current, never negative";
    "capacitance", "F", "charge per voltage";
    "inductance", "H", "magnetic flux linkage per current";
];

pub fn find(name: &str) -> Option<&'static Quantity> {
    QUANTITIES.iter().find(|q| q.name == name)
}

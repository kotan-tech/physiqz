//! Physical constants: CODATA 2022, plus IAU nominal values for astronomy.

use serde::Serialize;

#[derive(Debug, Clone, Copy, Serialize)]
pub struct Constant {
    pub symbol: &'static str,
    pub name: &'static str,
    pub value: f64,
    /// Standard uncertainty; 0 means exact by definition.
    pub uncertainty: f64,
    pub unit: &'static str,
    pub source: &'static str,
}

const CODATA: &str = "CODATA 2022";
const IAU2012: &str = "IAU 2012 Resolution B2";
const IAU2015: &str = "IAU 2015 Resolution B3 (nominal)";

macro_rules! constants {
    ($($symbol:literal, $name:literal, $value:expr, $u:expr, $unit:literal, $source:expr;)*) => {
        &[$(Constant { symbol: $symbol, name: $name, value: $value, uncertainty: $u,
                       unit: $unit, source: $source },)*]
    };
}

#[rustfmt::skip]
pub const CONSTANTS: &[Constant] = constants![
    "c", "speed of light in vacuum", 299_792_458.0, 0.0, "m/s", CODATA;
    "h", "Planck constant", 6.626_070_15e-34, 0.0, "J s", CODATA;
    "hbar", "reduced Planck constant", 6.626_070_15e-34 / (2.0 * std::f64::consts::PI), 0.0, "J s", CODATA;
    "e", "elementary charge", 1.602_176_634e-19, 0.0, "C", CODATA;
    "k_B", "Boltzmann constant", 1.380_649e-23, 0.0, "J/K", CODATA;
    "N_A", "Avogadro constant", 6.022_140_76e23, 0.0, "1/mol", CODATA;
    "R", "molar gas constant", 1.380_649e-23 * 6.022_140_76e23, 0.0, "J/(mol K)", CODATA;
    "sigma_SB", "Stefan-Boltzmann constant", 5.670_374_419e-8, 0.0, "W/(m^2 K^4)", CODATA;
    "g_n", "standard acceleration of gravity", 9.806_65, 0.0, "m/s^2", CODATA;
    "G", "Newtonian constant of gravitation", 6.674_30e-11, 0.000_15e-11, "m^3/(kg s^2)", CODATA;
    "alpha", "fine-structure constant", 7.297_352_564_3e-3, 1.1e-12, "1", CODATA;
    "mu_0", "vacuum magnetic permeability", 1.256_637_061_27e-6, 2.0e-16, "N/A^2", CODATA;
    "eps_0", "vacuum electric permittivity", 8.854_187_818_8e-12, 1.4e-21, "F/m", CODATA;
    "m_e", "electron mass", 9.109_383_713_9e-31, 2.8e-40, "kg", CODATA;
    "m_mu", "muon mass", 1.883_531_627e-28, 4.2e-36, "kg", CODATA;
    "m_p", "proton mass", 1.672_621_925_95e-27, 5.2e-37, "kg", CODATA;
    "m_n", "neutron mass", 1.674_927_500_56e-27, 8.5e-37, "kg", CODATA;
    "u", "atomic mass constant", 1.660_539_068_92e-27, 5.2e-37, "kg", CODATA;
    "R_inf", "Rydberg constant", 10_973_731.568_157, 1.2e-5, "1/m", CODATA;
    "a_0", "Bohr radius", 5.291_772_105_44e-11, 8.2e-21, "m", CODATA;
    "mu_B", "Bohr magneton", 9.274_010_065_7e-24, 2.9e-33, "J/T", CODATA;
    "au", "astronomical unit", 149_597_870_700.0, 0.0, "m", IAU2012;
    "GM_sun", "solar mass parameter", 1.327_124_4e20, 0.0, "m^3/s^2", IAU2015;
    "R_sun", "solar radius", 6.957e8, 0.0, "m", IAU2015;
    "L_sun", "solar luminosity", 3.828e26, 0.0, "W", IAU2015;
    "GM_earth", "terrestrial mass parameter", 3.986_004e14, 0.0, "m^3/s^2", IAU2015;
    "R_earth", "terrestrial equatorial radius", 6.3781e6, 0.0, "m", IAU2015;
];

pub const G: f64 = 6.674_30e-11;
pub const G_N: f64 = 9.806_65;

pub fn find(symbol: &str) -> Option<&'static Constant> {
    CONSTANTS.iter().find(|c| c.symbol == symbol)
}

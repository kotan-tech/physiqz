//! The cores must not contradict each other: one meaning per name, one owner per law, one
//! currency between domains.

use physiqz::core::ports::{Domain, Ledger, Port};
use physiqz::core::quantities::{find, QUANTITIES};
use physiqz::core::registry::{conflicts, Role};
use physiqz::core::units::parse_unit;
use std::collections::HashMap;

#[test]
fn no_law_has_two_owners() {
    let cores = physiqz::cores();
    assert_eq!(conflicts(&cores), Vec::<String>::new());
    for c in &cores {
        assert!(!c.validity.is_empty(), "{} does not say where it holds", c.id);
        assert_eq!(c.owns.is_empty(), c.role == Role::Reference, "{}", c.id);
    }
    // The check itself must notice a conflict.
    let twice: Vec<_> = cores.iter().chain(&cores).copied().collect();
    assert!(!conflicts(&twice).is_empty());
}

#[test]
fn every_model_belongs_to_a_core() {
    let cores = physiqz::cores();
    for m in physiqz::models() {
        let id = m.info().id;
        assert!(cores.iter().any(|c| id.starts_with(&format!("{}.", c.id))), "{id}");
    }
}

#[test]
fn one_name_means_one_thing() {
    let mut seen = HashMap::new();
    let mut check = |owner: &str, name: &str, unit: &str| {
        let name = name.trim_end_matches(|c: char| c.is_ascii_digit() || c == '_');
        let dim = parse_unit(unit).unwrap_or_else(|e| panic!("{owner} {name}: {e}")).dim;
        let (first, known) = seen.entry(name.to_string()).or_insert((owner.to_string(), dim)).clone();
        assert_eq!(known, dim, "'{name}' has one dimension in {first} and another in {owner}");
    };
    for q in QUANTITIES {
        check("the dictionary", q.name, q.unit);
    }
    for m in physiqz::models() {
        let info = m.info();
        for p in info.params {
            check(info.id, p.name, &p.si_unit());
        }
    }
    assert!(find("mass").is_some());
}

#[test]
fn every_domain_trades_in_watts() {
    let watt = parse_unit("W").unwrap().dim;
    for d in Domain::ALL {
        let (effort, flow) = d.units();
        let unit = format!("({effort}) ({flow})");
        assert_eq!(parse_unit(&unit).unwrap().dim, watt, "{d:?}");
        assert_eq!(Port { domain: d, effort: 3.0, flow: -2.0 }.power(), -6.0);
    }
    let l = Ledger { kinetic: 1.0, potential: 2.0, heat: 3.0, supplied: 6.0 };
    assert_eq!(l.balance(), 0.0);
}

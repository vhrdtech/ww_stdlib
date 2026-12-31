//! Numbers and units.

use exact_units::{Prefix, SIExprOwned, units};
use ww_kdl::{Decimal, UnitProblem, Units};

#[test]
fn decimals_keep_what_was_written() {
    for (text, digits, decimals) in [
        ("0", 0, 0),
        ("-12.50", -1250, 2),
        ("+3", 3, 0),
        ("0.000000001", 1, 9),
        ("1_000", 1000, 0),
        ("999999999", 999_999_999, 0),
    ] {
        let read = Decimal::parse(text).unwrap();
        assert_eq!((read.digits, read.decimals), (digits, decimals), "{text}");
    }
    for text in [
        "",
        "-",
        ".5",
        "5.",
        "1e3",
        "0x10",
        "1000000000",
        "0.0000000001",
        "1.2.3",
        "#inf",
    ] {
        assert_eq!(Decimal::parse(text), None, "{text}");
    }
    for text in ["0", "-0.05", "12.50", "-999999999", "0.000000001"] {
        assert_eq!(Decimal::parse(text).unwrap().to_string(), text);
    }
}

#[test]
fn a_unit_is_split_into_prefix_and_unit() {
    let units = Units::si();
    for (symbol, prefix, bare) in [
        ("mV", Prefix::Milli, "V"),
        ("Wh", Prefix::Unit, "Wh"),
        ("%", Prefix::Centi, ""),
        ("kV/ms", Prefix::Mega, "V/s"),
        ("mm²", Prefix::Micro, "m²"),
    ] {
        let unit = units
            .read(symbol)
            .unwrap_or_else(|e| panic!("{symbol}: {e}"));
        assert_eq!(unit.symbol, symbol);
        assert_eq!(unit.prefix, prefix, "{symbol}");
        assert_eq!(
            unit.unit.symbol(&units::TABLE).to_string(),
            bare,
            "{symbol}"
        );
    }
    let warm = units.read("°C").unwrap();
    assert_eq!(warm.unit.symbol(&units::TABLE).to_string(), "K");
    assert_eq!(warm.scale.unwrap().name, "Celsius");
    assert_eq!(units.read("K").unwrap().scale, None);
    assert!(matches!(units.read("V").unwrap().unit, SIExprOwned::Ref(_)));
    assert_eq!(units.read("Vault"), Err(UnitProblem::Unknown));
    assert_eq!(units.read(""), Err(UnitProblem::Unknown));
}

mod own {
    exact_units::unit! {
        /// One turn of the handle.
        pub struct Crank = "crank" (long "crank"), base;
    }
}

#[test]
fn a_unit_of_another_crate_stands_in_full() {
    use exact_units::Unit;
    let tables: [&[&exact_units::UnitExpr]; 2] = [units::ALL, &[own::Crank::EXPR]];
    let unit = Units::new(&tables).read("crank/s").unwrap();
    let SIExprOwned::Div(above, _) = &unit.unit else {
        panic!("{:?}", unit.unit);
    };
    assert!(matches!(**above, SIExprOwned::Def(_)), "{above:?}");
}

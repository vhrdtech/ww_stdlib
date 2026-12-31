//! Numbers as written, and their units.

use exact_units::origins::{Celsius, Fahrenheit};
use exact_units::registry::ParseError;
use exact_units::{Exact, Magnitude, Prefix, Registry, SIExprOwned, UnitExpr, units};
use exact_units::{MarkerIdOwned, Origin as _, OriginDef};
use std::fmt;

/// A decimal number with every digit that was written: `2.50` is 250 with 2 decimals.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Decimal {
    /// The digits without the decimal point, at most 9.
    pub digits: i32,
    /// How many of them stand after the point.
    pub decimals: u8,
}

impl Decimal {
    /// Reads `-12.50`. `None` for more than 9 digits, an exponent, or another base than 10.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let (negative, rest) = match text.strip_prefix('-') {
            Some(rest) => (true, rest),
            None => (false, text.strip_prefix('+').unwrap_or(text)),
        };
        let (whole, part) = rest.split_once('.').unwrap_or((rest, ""));
        let decimals = part.bytes().filter(|b| *b != b'_').count();
        if whole.is_empty() || (part.is_empty() && rest.contains('.')) || decimals > 9 {
            return None;
        }
        let mut digits = 0_i32;
        for b in whole.bytes().chain(part.bytes()).filter(|b| *b != b'_') {
            let digit = i32::from(b.checked_sub(b'0').filter(|d| *d <= 9)?);
            digits = digits.checked_mul(10)?.checked_add(digit)?;
        }
        if digits > 999_999_999 {
            return None;
        }
        Some(Self {
            digits: if negative {
                digits.checked_neg()?
            } else {
                digits
            },
            decimals: u8::try_from(decimals).ok()?,
        })
    }
}

impl fmt::Display for Decimal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.digits < 0 {
            f.write_str("-")?;
        }
        let decimals = usize::from(self.decimals);
        let width = decimals.saturating_add(1);
        let digits = format!("{:0width$}", self.digits.unsigned_abs());
        let (whole, part) = digits.split_at(digits.len().saturating_sub(decimals));
        f.write_str(whole)?;
        if part.is_empty() {
            Ok(())
        } else {
            write!(f, ".{part}")
        }
    }
}

/// A number and the unit written before it: `(mV)10`.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Quantity<'t> {
    /// The number.
    pub number: Decimal,
    /// The unit as written, `None` for a plain number.
    pub unit: Option<&'t str>,
}

/// A unit that was read from text.
#[derive(Clone, Debug, PartialEq)]
pub struct Unit {
    /// As written, `mV`.
    pub symbol: String,
    /// The factor between the symbol and `unit`.
    pub prefix: Prefix,
    /// The unit without the prefix. A unit of `exact_units` is a reference, any other stands in full.
    pub unit: SIExprOwned,
    /// The scale with a zero of its own: `exact_units::Celsius` for `°C`, whose unit is the kelvin.
    pub scale: Option<MarkerIdOwned>,
}

/// What is wrong with a unit.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum UnitProblem {
    /// No unit is called so.
    Unknown,
    /// Two units are called so.
    TwoMeanings,
    /// It has too many factors, or a factor that no prefix says.
    TooComplex,
    /// It measures something else.
    OtherQuantity,
    /// It has a zero of its own (`°C`), and an amount is wanted.
    Scale,
    /// The number is not exact in the unit it is wanted in.
    Inexact,
}

impl fmt::Display for UnitProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Unknown => "no unit is called so",
            Self::TwoMeanings => "two units are called so",
            Self::TooComplex => "it is too complex",
            Self::OtherQuantity => "it measures something else",
            Self::Scale => "it has a zero of its own, and an amount is wanted",
            Self::Inexact => "the number is not exact in the unit it is wanted in",
        })
    }
}

impl From<ParseError<'_>> for UnitProblem {
    fn from(e: ParseError<'_>) -> Self {
        match e {
            ParseError::Ambiguous { .. } => Self::TwoMeanings,
            ParseError::TooComplex => Self::TooComplex,
            ParseError::Mismatch => Self::OtherQuantity,
            ParseError::Inexact => Self::Inexact,
            _ => Self::Unknown,
        }
    }
}

/// The tables with every unit of `exact_units`.
static SI: [&[&UnitExpr]; 1] = [units::ALL];

/// The scales that a number can be read on.
static SCALES: [OriginDef; 2] = [Celsius::DEF, Fahrenheit::DEF];

fn scale(symbol: &str) -> Option<&'static OriginDef> {
    SCALES.iter().find(|scale| scale.symbol == symbol)
}

/// The units that a document can name.
#[derive(Copy, Clone)]
pub struct Units<'a> {
    registry: Registry<'a>,
}

impl Units<'static> {
    /// Every unit of `exact_units`.
    #[must_use]
    pub const fn si() -> Self {
        Units {
            registry: Registry::new(&SI),
        }
    }
}

impl<'a> Units<'a> {
    /// The units of `tables`: `units::ALL` of `exact_units`, and lists of a crate's own.
    #[must_use]
    pub const fn new(tables: &'a [&'a [&'a UnitExpr]]) -> Self {
        Units {
            registry: Registry::new(tables),
        }
    }

    /// Reads a unit: `mV`, `m/s`, `%`.
    pub fn read(&self, symbol: &str) -> Result<Unit, UnitProblem> {
        if let Some(scale) = scale(symbol) {
            let unit = scale.unit.def().ok_or(UnitProblem::Unknown)?.id;
            return Ok(Unit {
                symbol: symbol.to_owned(),
                prefix: Prefix::Unit,
                unit: SIExprOwned::Ref(unit.into()),
                scale: Some(scale.id.into()),
            });
        }
        let parsed = self.registry.parse_unit(symbol, None)?;
        let mut scale = Magnitude::ONE;
        let mut above: Option<SIExprOwned> = None;
        let mut below: Option<SIExprOwned> = None;
        for factor in parsed.factors() {
            let prefix = factor.reading.prefix;
            scale = prefix
                .magnitude()
                .and_then(|m| m.checked_powi(factor.exp).ok())
                .and_then(|m| scale.checked_mul(m).ok())
                .ok_or(UnitProblem::TooComplex)?;
            let id = factor.reading.def.id;
            let named = if id.crate_name == "exact_units" {
                SIExprOwned::Ref(id.into())
            } else {
                SIExprOwned::Def((*factor.reading.def).into())
            };
            let power = factor.exp.unsigned_abs();
            let powered = if power == 1 {
                named
            } else {
                let power = i8::try_from(power).map_err(|_e| UnitProblem::TooComplex)?;
                SIExprOwned::Pow(Box::new(named), power)
            };
            let side = if factor.exp > 0 {
                &mut above
            } else {
                &mut below
            };
            *side = Some(match side.take() {
                Some(product) => SIExprOwned::Mul(Box::new(product), Box::new(powered)),
                None => powered,
            });
        }
        let unit = match (above, below) {
            (Some(above), None) => above,
            (Some(above), Some(below)) => SIExprOwned::Div(Box::new(above), Box::new(below)),
            (None, Some(below)) => SIExprOwned::Pow(Box::new(below), -1),
            (None, None) => return Err(UnitProblem::Unknown),
        };
        Ok(Unit {
            symbol: symbol.to_owned(),
            prefix: Prefix::from_magnitude(&scale).ok_or(UnitProblem::TooComplex)?,
            unit,
            scale: None,
        })
    }

    /// The quantity in the unit `U`, converted exactly: `(mV)10` as 0.01 V. [`Exact::to`] gives a typed number of it.
    pub fn exact<U: exact_units::Unit>(
        &self,
        quantity: Quantity<'_>,
    ) -> Result<Exact<U>, UnitProblem> {
        if quantity.unit.and_then(scale).is_some() {
            return Err(UnitProblem::Scale);
        }
        let text = match quantity.unit {
            Some(unit) => format!("{} {unit}", quantity.number),
            None => quantity.number.to_string(),
        };
        Ok(self.registry.parse::<U>(&text)?)
    }
}

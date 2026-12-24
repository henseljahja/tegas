//! Exact decimal numbers. There is no floating point anywhere.

use std::cmp::Ordering;
use std::fmt;

/// An exact decimal. `digits` are the digits without the point, most
/// significant first, and `scale` of them are after the point.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Decimal {
    negative: bool,
    digits: Vec<u8>,
    scale: usize,
}

impl Decimal {
    /// Reads `["-"] 1*digit ["." 1*digit]`. Extra zeros are accepted.
    pub fn parse(text: &str) -> Option<Decimal> {
        let (negative, rest) = match text.strip_prefix('-') {
            Some(rest) => (true, rest),
            None => (false, text),
        };
        let (int, frac) = match rest.split_once('.') {
            Some((i, f)) if !f.is_empty() => (i, f),
            Some(_) => return None,
            None => (rest, ""),
        };
        if int.is_empty() || !int.bytes().chain(frac.bytes()).all(|b| b.is_ascii_digit()) {
            return None;
        }
        let digits = int.bytes().chain(frac.bytes()).map(|b| b - b'0').collect();
        Some(Decimal::new(negative, digits, frac.len()))
    }

    fn new(negative: bool, mut digits: Vec<u8>, mut scale: usize) -> Decimal {
        while scale > 0 && digits.last() == Some(&0) {
            digits.pop();
            scale -= 1;
        }
        let lead = digits.iter().take_while(|&&d| d == 0).count();
        let drop = lead.min(digits.len().saturating_sub(scale));
        digits.drain(..drop);
        let zero = digits.iter().all(|&d| d == 0);
        if zero {
            digits.clear();
            scale = 0;
        }
        Decimal {
            negative: negative && !zero,
            digits,
            scale,
        }
    }

    pub fn is_zero(&self) -> bool {
        self.digits.is_empty()
    }

    pub fn is_negative(&self) -> bool {
        self.negative
    }

    /// The digits of `self` at the given scale and length.
    fn aligned(&self, scale: usize, len: usize) -> Vec<u8> {
        let mut out = vec![0; len.saturating_sub(self.digits.len() + scale - self.scale)];
        out.extend_from_slice(&self.digits);
        out.resize(out.len() + scale - self.scale, 0);
        out
    }

    fn aligned_pair(&self, other: &Decimal) -> (Vec<u8>, Vec<u8>, usize) {
        let scale = self.scale.max(other.scale);
        let len = (self.digits.len() + scale - self.scale)
            .max(other.digits.len() + scale - other.scale)
            + 1;
        (self.aligned(scale, len), other.aligned(scale, len), scale)
    }

    pub fn add(&self, other: &Decimal) -> Decimal {
        let (mut a, mut b, scale) = self.aligned_pair(other);
        let mut negative = self.negative;
        if self.negative == other.negative {
            let mut carry = 0;
            for i in (0..a.len()).rev() {
                let sum = a[i] + b[i] + carry;
                a[i] = sum % 10;
                carry = sum / 10;
            }
        } else {
            if a < b {
                std::mem::swap(&mut a, &mut b);
                negative = other.negative;
            }
            let mut borrow = 0;
            for i in (0..a.len()).rev() {
                let sub = b[i] + borrow;
                borrow = u8::from(a[i] < sub);
                a[i] = a[i] + 10 * borrow - sub;
            }
        }
        Decimal::new(negative, a, scale)
    }

    pub fn mul(&self, other: &Decimal) -> Decimal {
        let mut out = vec![0u32; self.digits.len() + other.digits.len()];
        for (i, &a) in self.digits.iter().enumerate().rev() {
            let mut carry = 0;
            for (j, &b) in other.digits.iter().enumerate().rev() {
                let v = out[i + j + 1] + u32::from(a) * u32::from(b) + carry;
                out[i + j + 1] = v % 10;
                carry = v / 10;
            }
            out[i] += carry;
        }
        Decimal::new(
            self.negative != other.negative,
            out.into_iter().map(|d| d as u8).collect(),
            self.scale + other.scale,
        )
    }
}

impl Ord for Decimal {
    fn cmp(&self, other: &Decimal) -> Ordering {
        match (self.negative, other.negative) {
            (false, true) => Ordering::Greater,
            (true, false) => Ordering::Less,
            (negative, _) => {
                let (a, b, _) = self.aligned_pair(other);
                if negative {
                    b.cmp(&a)
                } else {
                    a.cmp(&b)
                }
            }
        }
    }
}

impl PartialOrd for Decimal {
    fn partial_cmp(&self, other: &Decimal) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Writes the shortest spelling: no zeros at the end of the fraction.
impl fmt::Display for Decimal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.negative {
            f.write_str("-")?;
        }
        let point = self.digits.len().saturating_sub(self.scale);
        if point == 0 {
            f.write_str("0")?;
        }
        for d in &self.digits[..point] {
            write!(f, "{d}")?;
        }
        if self.scale > 0 {
            f.write_str(".")?;
            for _ in self.digits.len()..self.scale {
                f.write_str("0")?;
            }
            for d in &self.digits[point..] {
                write!(f, "{d}")?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> Decimal {
        Decimal::parse(s).unwrap()
    }

    #[test]
    fn exact_arithmetic() {
        assert_eq!(d("0.1").add(&d("0.2")), d("0.3"));
        assert_eq!(d("1").add(&d("-1.5")).to_string(), "-0.5");
        assert_eq!(d("-5").add(&d("5")).to_string(), "0");
        assert_eq!(d("999").add(&d("1")).to_string(), "1000");
        assert_eq!(d("0.05").mul(&d("3")).to_string(), "0.15");
        assert_eq!(d("12.5").mul(&d("-8")).to_string(), "-100");
        assert_eq!(d("0.001").to_string(), "0.001");
        assert!(d("-2") < d("-1.5") && d("10") > d("9.99"));
        let big = "9".repeat(100);
        assert_eq!(
            d(&big).add(&d("1")).to_string(),
            format!("1{}", "0".repeat(100))
        );
    }
}

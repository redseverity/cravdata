use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CandidateError {
    EmptyCharset,
    InvalidLengthRange,
    DuplicateSymbols,
    CharsetTooLarge,
    KeyspaceOverflow,
}

impl fmt::Display for CandidateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::EmptyCharset => "charset must contain at least one Unicode scalar value",
            Self::InvalidLengthRange => {
                "minimum length must be nonzero and no greater than maximum length"
            }
            Self::DuplicateSymbols => "charset must not contain duplicate Unicode scalar values",
            Self::CharsetTooLarge => "charset exceeds the configured symbol limit",
            Self::KeyspaceOverflow => "keyspace cardinality exceeds u128 capacity",
        })
    }
}
impl std::error::Error for CandidateError {}

#[derive(Debug, Clone)]
pub struct CandidateSpace {
    symbols: Vec<char>,
    min_len: usize,
    max_len: usize,
    size: u128,
    powers: Vec<u128>,
}

impl CandidateSpace {
    pub fn new(charset: &str, min_len: usize, max_len: usize) -> Result<Self, CandidateError> {
        let symbols: Vec<char> = charset.chars().collect();
        if symbols.is_empty() {
            return Err(CandidateError::EmptyCharset);
        }
        if symbols.len() > crate::limits::MAX_CHARSET_SYMBOLS {
            return Err(CandidateError::CharsetTooLarge);
        }
        if min_len == 0 || min_len > max_len || max_len > crate::limits::MAX_CANDIDATE_LENGTH {
            return Err(CandidateError::InvalidLengthRange);
        }
        let mut unique = symbols.clone();
        unique.sort_unstable();
        unique.dedup();
        if unique.len() != symbols.len() {
            return Err(CandidateError::DuplicateSymbols);
        }

        let base = symbols.len() as u128;
        let mut power = 1_u128;
        let mut size = 0_u128;
        let mut powers = vec![1_u128; max_len + 1];
        for (len, slot) in powers.iter_mut().enumerate().skip(1) {
            power = power
                .checked_mul(base)
                .ok_or(CandidateError::KeyspaceOverflow)?;
            *slot = power;
            if len >= min_len {
                size = size
                    .checked_add(power)
                    .ok_or(CandidateError::KeyspaceOverflow)?;
            }
        }
        Ok(Self {
            symbols,
            min_len,
            max_len,
            size,
            powers,
        })
    }

    pub const fn size(&self) -> u128 {
        self.size
    }
    pub const fn max_len(&self) -> usize {
        self.max_len
    }

    pub fn decode_into(&self, mut index: u128, output: &mut String) -> bool {
        if index >= self.size {
            return false;
        }
        let mut length = self.min_len;
        loop {
            let count = self.powers[length];
            if index < count {
                break;
            }
            index -= count;
            length += 1;
            if length > self.max_len {
                return false;
            }
        }
        output.clear();
        for position in 0..length {
            let divisor = self.powers[length - position - 1];
            let digit = (index / divisor) as usize;
            index %= divisor;
            output.push(self.symbols[digit]);
        }
        true
    }

    #[cfg(test)]
    pub fn decode(&self, index: u128) -> Option<String> {
        let mut output = String::with_capacity(self.max_len);
        self.decode_into(index, &mut output).then_some(output)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn computes_keyspace_and_decodes_in_stable_order() {
        let space = CandidateSpace::new("ab", 1, 2).unwrap();
        assert_eq!(space.size(), 6);
        assert_eq!(space.decode(0).as_deref(), Some("a"));
        assert_eq!(space.decode(2).as_deref(), Some("aa"));
        assert_eq!(space.decode(5).as_deref(), Some("bb"));
        assert_eq!(space.decode(6), None);
    }
    #[test]
    fn rejects_invalid_inputs_and_overflow() {
        assert_eq!(
            CandidateSpace::new("", 1, 2).unwrap_err(),
            CandidateError::EmptyCharset
        );
        assert_eq!(
            CandidateSpace::new("aa", 1, 2).unwrap_err(),
            CandidateError::DuplicateSymbols
        );
        assert_eq!(
            CandidateSpace::new("ab", 0, 2).unwrap_err(),
            CandidateError::InvalidLengthRange
        );
        assert_eq!(
            CandidateSpace::new("x".repeat(256).as_str(), 1, 100).unwrap_err(),
            CandidateError::DuplicateSymbols
        );
        assert_eq!(
            CandidateSpace::new(
                &(0..256).filter_map(char::from_u32).collect::<String>(),
                1,
                100
            )
            .unwrap_err(),
            CandidateError::KeyspaceOverflow
        );
        let oversized = (0..=crate::limits::MAX_CHARSET_SYMBOLS as u32)
            .filter_map(char::from_u32)
            .collect::<String>();
        assert_eq!(
            CandidateSpace::new(&oversized, 1, 1).unwrap_err(),
            CandidateError::CharsetTooLarge
        );
    }
}

//! Card encoding: `card = rank * 4 + suit`, rank `0 = 2 … 12 = A`, suit `0..4` (c, d, h, s).

pub type Card = u8;

pub const RANK_CHARS: [char; 13] = [
    '2', '3', '4', '5', '6', '7', '8', '9', 'T', 'J', 'Q', 'K', 'A',
];
pub const SUIT_CHARS: [char; 4] = ['c', 'd', 'h', 's'];

#[inline]
pub const fn make(rank: u8, suit: u8) -> Card {
    rank * 4 + suit
}

#[inline]
pub const fn rank(card: Card) -> u8 {
    card >> 2
}

#[inline]
pub const fn suit(card: Card) -> u8 {
    card & 3
}

pub fn rank_from_char(c: char) -> Option<u8> {
    RANK_CHARS
        .iter()
        .position(|&r| r == c.to_ascii_uppercase())
        .map(|p| p as u8)
}

pub fn suit_from_char(c: char) -> Option<u8> {
    SUIT_CHARS
        .iter()
        .position(|&s| s == c.to_ascii_lowercase())
        .map(|p| p as u8)
}

/// Parse a card like `"As"` or `"td"`.
pub fn parse(s: &str) -> Option<Card> {
    let mut it = s.chars();
    let r = rank_from_char(it.next()?)?;
    let su = suit_from_char(it.next()?)?;
    if it.next().is_some() {
        return None;
    }
    Some(make(r, su))
}

/// Parse a run of cards like `"AsKd7h"`.
pub fn parse_many(s: &str) -> Option<Vec<Card>> {
    let chars: Vec<char> = s.chars().filter(|c| !c.is_whitespace()).collect();
    if !chars.len().is_multiple_of(2) {
        return None;
    }
    chars
        .chunks(2)
        .map(|ch| Some(make(rank_from_char(ch[0])?, suit_from_char(ch[1])?)))
        .collect()
}

pub fn to_string(card: Card) -> String {
    format!(
        "{}{}",
        RANK_CHARS[rank(card) as usize],
        SUIT_CHARS[suit(card) as usize]
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip() {
        for c in 0..52u8 {
            assert_eq!(parse(&to_string(c)), Some(c));
        }
        assert_eq!(parse("As"), Some(51));
        assert_eq!(parse("2c"), Some(0));
        assert_eq!(parse_many("AsKd").unwrap(), vec![51, 45]);
    }
}

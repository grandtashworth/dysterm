//! Titles written again in runes, along the foot of the console.

/// Transliterate into Elder Futhark. Words are parted by a single rune stop.
/// Characters with no rune (digits, punctuation) are left out.
pub fn transliterate(text: &str) -> String {
    let lower: Vec<char> = text.to_lowercase().chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < lower.len() {
        let (c, next) = (lower[i], lower.get(i + 1).copied());
        let pair = match (c, next) {
            ('t', Some('h')) => Some('ᚦ'),
            ('n', Some('g')) => Some('ᛜ'),
            _ => None,
        };
        if let Some(rune) = pair {
            out.push(rune);
            i += 2;
            continue;
        }
        match c {
            'x' => out.push_str("ᚲᛊ"),
            _ => match rune(c) {
                Some(r) => out.push(r),
                None if !c.is_alphanumeric() && !out.is_empty() && !out.ends_with('᛫') => out.push('᛫'),
                None => {}
            },
        }
        i += 1;
    }
    out.trim_end_matches('᛫').to_string()
}

fn rune(c: char) -> Option<char> {
    Some(match c {
        'a' => 'ᚨ',
        'b' => 'ᛒ',
        'c' | 'k' | 'q' => 'ᚲ',
        'd' => 'ᛞ',
        'e' => 'ᛖ',
        'f' => 'ᚠ',
        'g' => 'ᚷ',
        'h' => 'ᚺ',
        'i' | 'y' => 'ᛁ',
        'j' => 'ᛃ',
        'l' => 'ᛚ',
        'm' => 'ᛗ',
        'n' => 'ᚾ',
        'o' => 'ᛟ',
        'p' => 'ᛈ',
        'r' => 'ᚱ',
        's' => 'ᛊ',
        't' => 'ᛏ',
        'u' | 'v' => 'ᚢ',
        'w' => 'ᚹ',
        'z' => 'ᛉ',
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pairs_and_stops() {
        assert_eq!(transliterate("the thing"), "ᚦᛖ᛫ᚦᛁᛜ");
        assert_eq!(transliterate("~/src: vim"), "ᛊᚱᚲ᛫ᚢᛁᛗ");
        assert_eq!(transliterate("42 !!"), "");
    }
}

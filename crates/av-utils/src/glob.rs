//! File names matched by a pattern.

// ----------------------------------------------------------------------------
/// Whether the file name `name` matches `pattern`: `*` stands for any
/// characters, `?` for one; letters match in any case, as on Windows.
pub fn glob_match(pattern: &str, name: &str) -> bool {
    let pattern: Vec<char> = pattern.chars().flat_map(char::to_lowercase).collect();
    let name: Vec<char> = name.chars().flat_map(char::to_lowercase).collect();
    let (mut p, mut n) = (0, 0);
    // Where the last `*` was, and the name position it was last tried at.
    let mut star: Option<(usize, usize)> = None;
    while n < name.len() {
        match pattern.get(p) {
            Some('*') => {
                star = Some((p, n));
                p += 1;
            }
            Some(&c) if c == '?' || c == name[n] => {
                p += 1;
                n += 1;
            }
            _ => match star {
                // Let the `*` take one more character, and go on after it.
                Some((star_p, star_n)) => {
                    star = Some((star_p, star_n + 1));
                    p = star_p + 1;
                    n = star_n + 1;
                }
                None => return false,
            },
        }
    }
    pattern[p..].iter().all(|&c| c == '*')
}

#[cfg(test)]
mod tests {
    use super::*;

    // ------------------------------------------------------------------------
    #[test]
    fn patterns_match_file_names_in_any_case() {
        assert!(glob_match("*.jpg", "scan_0806.JPG"));
        assert!(glob_match("*.jpg", ".jpg"));
        assert!(!glob_match("*.jpg", "scan.jpeg"));
        assert!(!glob_match("*.jpg", "scan.jpg.txt"));
        assert!(glob_match(
            "WhatsApp Chat*.txt",
            "whatsapp chat with Maya.txt"
        ));
        assert!(glob_match("scan_????.png", "scan_0806.png"));
        assert!(!glob_match("scan_????.png", "scan_806.png"));
        assert!(glob_match("*a*b*c", "xxaxxbxbxxc"));
        assert!(glob_match("*", "anything"));
        assert!(!glob_match("", "x"));
        assert!(
            glob_match("K\u{f6}ln*", "K\u{d6}LN.pdf"),
            "beyond ASCII too"
        );
    }
}

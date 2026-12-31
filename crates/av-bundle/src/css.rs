//! The page's CSS: minified for the release build, and the check that a
//! color is only the tokens' (`architecture.md#css`).

// ----------------------------------------------------------------------------
/// Minify `css` without changing what it means: comments are dropped,
/// whitespace collapses to one space and goes where it can't matter -- after
/// `{ } ; , > :` and before `{ } ; , >` -- and the `;` before a `}` goes.
/// Before `:` it stays (`a :hover` is a descendant combinator), and so it
/// does around `+ - *` (`calc(a + b)`). Strings and `\` escapes are copied
/// as they are.
pub fn minify(css: &str) -> String {
    const NO_SPACE_AFTER: &str = "{};,>:";
    const NO_SPACE_BEFORE: &str = "{};,>";

    let mut out = String::with_capacity(css.len());
    let mut chars = css.chars().peekable();
    let mut space = false;

    while let Some(c) = chars.next() {
        if c == '/' && chars.peek() == Some(&'*') {
            chars.next();
            let mut prev = '\0';
            for c in chars.by_ref() {
                if prev == '*' && c == '/' {
                    break;
                }
                prev = c;
            }
            continue;
        }

        if c.is_whitespace() {
            space = true;
            continue;
        }

        let tight = out
            .chars()
            .next_back()
            .is_none_or(|prev| NO_SPACE_AFTER.contains(prev));
        if space && !tight && !NO_SPACE_BEFORE.contains(c) {
            out.push(' ');
        }
        space = false;

        if c == '}' && out.ends_with(';') {
            out.pop();
        }
        out.push(c);

        match c {
            '"' | '\'' => {
                while let Some(s) = chars.next() {
                    out.push(s);
                    if s == '\\' {
                        out.extend(chars.next());
                    } else if s == c {
                        break;
                    }
                }
            }
            '\\' => out.extend(chars.next()),
            _ => {}
        }
    }

    out
}

// ----------------------------------------------------------------------------
/// The lines of `css` where a declaration's value has a color of its own: a
/// hex color, a color function, `white` or `black`. Only the tokens hold
/// colors, each with its dark value. A selector's `:` starts what looks like
/// a value too, but its `{` drops what was found in it (`#add-btn`).
pub fn color_literals(css: &str) -> Vec<usize> {
    const FUNCTIONS: &[&str] = &[
        "rgb", "rgba", "hsl", "hsla", "hwb", "lab", "lch", "oklab", "oklch", "color",
    ];
    const NAMES: &[&str] = &["white", "black"];
    let ident = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    let chars: Vec<char> = css.chars().collect();
    let mut lines = Vec::new();
    let mut found = Vec::new();
    let mut line = 1;
    let mut in_value = false;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let skip_to = match c {
            '/' if chars.get(i + 1) == Some(&'*') => (i + 2..chars.len().saturating_sub(1))
                .find(|&j| chars[j] == '*' && chars[j + 1] == '/')
                .map(|j| j + 2),
            '"' | '\'' => (i + 1..chars.len())
                .find(|&j| chars[j] == c && chars[j - 1] != '\\')
                .map(|j| j + 1),
            _ => None,
        };
        if let Some(end) = skip_to {
            line += chars[i..end].iter().filter(|&&c| c == '\n').count();
            i = end;
            continue;
        }
        match c {
            '\n' => line += 1,
            ':' => in_value = true,
            ';' | '}' => {
                lines.append(&mut found);
                in_value = false;
            }
            '{' => {
                found.clear();
                in_value = false;
            }
            '#' if in_value => {
                let digits = chars[i + 1..]
                    .iter()
                    .take_while(|c| c.is_ascii_hexdigit())
                    .count();
                let after = chars.get(i + 1 + digits).copied();
                if [3, 4, 6, 8].contains(&digits) && !after.is_some_and(ident) {
                    found.push(line);
                }
            }
            c if in_value && c.is_ascii_alphabetic() && (i == 0 || !ident(chars[i - 1])) => {
                let len = chars[i..].iter().take_while(|&&c| ident(c)).count();
                let word: String = chars[i..i + len].iter().collect();
                let call = chars.get(i + len) == Some(&'(');
                if NAMES.contains(&word.as_str()) || call && FUNCTIONS.contains(&word.as_str()) {
                    found.push(line);
                }
                i += len;
                continue;
            }
            _ => {}
        }
        i += 1;
    }
    lines
}

// ----------------------------------------------------------------------------
#[cfg(test)]
mod tests {
    use super::*;

    // ------------------------------------------------------------------------
    #[test]
    fn minifying_drops_comments_and_the_spaces_that_cant_matter() {
        let css = "/* the page */\na  >  b ,\nc {\n  color: red;\n  margin: 0 auto;\n}\n";
        assert_eq!(minify(css), "a>b,c{color:red;margin:0 auto}");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn minifying_keeps_the_spaces_that_mean_something() {
        assert_eq!(minify("a :hover { x: y }"), "a :hover{x:y}", "a descendant");
        assert_eq!(
            minify("a { width: calc(1px + 2px * 3) }"),
            "a{width:calc(1px + 2px * 3)}"
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn minifying_copies_strings_and_escapes_as_they_are() {
        assert_eq!(
            minify("a::after { content: \" /* x */ ;  \\\" \"; }"),
            "a::after{content:\" /* x */ ;  \\\" \"}"
        );
        assert_eq!(minify(".a\\:b { x: 'y  z' }"), ".a\\:b{x:'y  z'}");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_color_of_its_own_is_found_on_its_line() {
        let css =
            "a {\n  color: #fff;\n}\nb { background: rgb(0 0 0 / 50%); }\nc { color: white }\n";
        assert_eq!(color_literals(css), [2, 4, 5]);
    }

    // ------------------------------------------------------------------------
    #[test]
    fn tokens_names_and_selectors_are_no_colors() {
        let css = "#add-btn, a:hover #abc { color: var(--white); border: 1px solid var(--fg) }\n\
                   b { content: \"#fff\"; /* white */ color: whitesmoke }\n";
        assert!(color_literals(css).is_empty());
    }
}

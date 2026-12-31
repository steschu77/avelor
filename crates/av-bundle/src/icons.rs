//! The page's icons (Fluent UI System Icons, `app/static/icons`) as one
//! hidden SVG of symbols, each `#i-<name>`.

use std::collections::BTreeSet;

// ----------------------------------------------------------------------------
/// The sprite of `icons`, each a name and its file's SVG, in their order:
/// one hidden SVG of symbols, each `#i-<name>` with the file's `viewBox` and
/// shapes, their `fill` left to the page's CSS (`.icon`). A file without
/// them, an icon that none of `sources` refers to and a reference to an
/// icon that isn't there are the problems.
pub fn sprite(icons: &[(String, String)], sources: &[&str]) -> Result<String, Vec<String>> {
    let mut problems = Vec::new();
    let mut symbols = String::new();
    for (name, svg) in icons {
        match symbol(svg) {
            Ok((view_box, shapes)) => symbols.push_str(&format!(
                "<symbol id=\"i-{name}\" viewBox=\"{view_box}\">{shapes}</symbol>\n"
            )),
            Err(e) => problems.push(format!("icons/{name}.svg: {e}")),
        }
    }
    let used: BTreeSet<String> = sources.iter().flat_map(|text| refs(text)).collect();
    for (name, _) in icons {
        if !used.contains(name) {
            problems.push(format!(
                "icons/{name}.svg: no page source refers to #i-{name}"
            ));
        }
    }
    for name in &used {
        if !icons.iter().any(|(icon, _)| icon == name) {
            problems.push(format!("#i-{name}: there is no icons/{name}.svg"));
        }
    }
    if !problems.is_empty() {
        return Err(problems);
    }
    Ok(format!(
        "<svg style=\"display: none\" aria-hidden=\"true\">\n{symbols}</svg>\n"
    ))
}

// ----------------------------------------------------------------------------
/// The `viewBox` of `svg` and its shapes without their `fill`.
fn symbol(svg: &str) -> Result<(&str, String), &'static str> {
    let start = svg.find("<svg").ok_or("no <svg>")?;
    let (tag, rest) = svg[start..].split_once('>').ok_or("no end of <svg>")?;
    let view_box = tag
        .split_once("viewBox=\"")
        .and_then(|(_, after)| after.split_once('"'))
        .map(|(view_box, _)| view_box)
        .ok_or("no viewBox")?;
    let (shapes, _) = rest.rsplit_once("</svg>").ok_or("no </svg>")?;
    Ok((view_box, without_fill(shapes.trim())))
}

// ----------------------------------------------------------------------------
/// `svg` without its `fill` attributes.
fn without_fill(svg: &str) -> String {
    let mut out = String::new();
    let mut rest = svg;
    while let Some(at) = rest.find(" fill=\"") {
        out.push_str(&rest[..at]);
        let value = &rest[at + " fill=\"".len()..];
        rest = value.split_once('"').map_or("", |(_, after)| after);
    }
    out.push_str(rest);
    out
}

// ----------------------------------------------------------------------------
/// The icons `text` refers to: the names after `#i-`.
fn refs(text: &str) -> impl Iterator<Item = String> + '_ {
    text.match_indices("#i-")
        .map(|(at, _)| {
            text[at + "#i-".len()..]
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '-')
                .collect::<String>()
        })
        .filter(|name| !name.is_empty())
}

// ----------------------------------------------------------------------------
#[cfg(test)]
mod tests {
    use super::*;

    const ADD: &str = "<svg width=\"20\" height=\"20\" viewBox=\"0 0 20 20\" fill=\"none\" \
                       xmlns=\"http://www.w3.org/2000/svg\">\n\
                       <path d=\"M10 2.5Z\" fill=\"#212121\"/>\n</svg>\n";

    // ------------------------------------------------------------------------
    fn icons(list: &[(&str, &str)]) -> Vec<(String, String)> {
        list.iter()
            .map(|(name, svg)| (name.to_string(), svg.to_string()))
            .collect()
    }

    // ------------------------------------------------------------------------
    #[test]
    fn an_icon_is_a_symbol_of_its_shapes_without_their_fill() {
        let sprite = sprite(&icons(&[("add", ADD)]), &["<use href=\"#i-add\">"]).unwrap();
        assert_eq!(
            sprite,
            "<svg style=\"display: none\" aria-hidden=\"true\">\n\
             <symbol id=\"i-add\" viewBox=\"0 0 20 20\"><path d=\"M10 2.5Z\"/></symbol>\n\
             </svg>\n"
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn an_unused_icon_a_missing_one_and_a_broken_file_are_problems() {
        let icons = icons(&[("add", ADD), ("star", "<svg>")]);
        let problems = sprite(&icons, &["icon('#i-add'), '#i-gone', '#i-gone'"]).unwrap_err();
        assert_eq!(
            problems,
            [
                "icons/star.svg: no viewBox",
                "icons/star.svg: no page source refers to #i-star",
                "#i-gone: there is no icons/gone.svg",
            ]
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_reference_is_the_name_after_its_mark() {
        let found: Vec<String> = refs("a #i- b #i-arrow-up2. #i-x").collect();
        assert_eq!(found, ["arrow-up2", "x"]);
    }
}

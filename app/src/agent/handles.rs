//! Handles (assistant.md#tools): a model reads and writes a short handle (`e7`)
//! in place of an id, 36 characters a small model may copy wrong. The table
//! is worked out each turn from the conversation's shown path, so nothing is
//! stored for it; the reply is written with the real ids.

use av_utils::id::Id;

// ----------------------------------------------------------------------------
/// The ids a model was shown, in order: `e1` is the first.
#[derive(Debug, Default, Clone)]
pub struct Handles {
    ids: Vec<Id>,
}

impl Handles {
    // ------------------------------------------------------------------------
    /// The handle of `id`, a new one if it has none yet.
    pub fn of(&mut self, id: Id) -> String {
        let n = match self.ids.iter().position(|known| *known == id) {
            Some(i) => i + 1,
            None => {
                self.ids.push(id);
                self.ids.len()
            }
        };
        format!("e{n}")
    }

    // ------------------------------------------------------------------------
    /// The id of `handle`, if the model was shown it. A model may also copy
    /// an id it was shown.
    pub fn id(&self, handle: &str) -> Option<Id> {
        let handle = handle.trim();
        if let Some(n) = handle
            .strip_prefix('e')
            .and_then(|n| n.parse::<usize>().ok())
        {
            return n.checked_sub(1).and_then(|i| self.ids.get(i)).copied();
        }
        let id = Id::parse(handle).ok()?;
        self.ids.contains(&id).then_some(id)
    }

    // ------------------------------------------------------------------------
    /// `text` as a model reads it: each id after `id:` or `@` (a link into
    /// the vault, a contact) its handle.
    pub fn for_model(&mut self, text: &str) -> String {
        let bytes = text.as_bytes();
        let mut out = String::with_capacity(text.len());
        let (mut i, mut copied) = (0, 0);
        while i < bytes.len() {
            let prefix = if bytes[i..].starts_with(b"id:") {
                3
            } else if bytes[i] == b'@' {
                1
            } else {
                0
            };
            let start = i + prefix;
            let id = (prefix > 0)
                .then(|| text.get(start..start + 36).and_then(id_at))
                .flatten();
            if let Some(id) = id {
                out.push_str(&text[copied..start]);
                out.push_str(&self.of(id));
                i = start + 36;
                copied = i;
            } else {
                i += 1;
            }
        }
        out.push_str(&text[copied..]);
        out
    }

    // ------------------------------------------------------------------------
    /// `text` as the vault keeps it: each link `[label](id:e7)` with its id,
    /// and what `name` gives as its label where that is only the handle; one
    /// to a handle the model wasn't shown becomes its label.
    pub fn for_vault(&self, text: &str, name: impl Fn(Id) -> Option<String>) -> String {
        const LINK: &str = "](id:";
        let mut out = String::with_capacity(text.len());
        let mut rest = text;
        while let Some(at) = rest.find(LINK) {
            let target = at + LINK.len();
            let Some(close) = rest[target..].find(')').map(|n| target + n) else {
                break; // still streaming in
            };
            let handle = &rest[target..close];
            match (opening(&rest[..at]), self.id(handle)) {
                (Some(open), Some(id)) => {
                    let label = &rest[open + 1..at];
                    let named = is_handle(label, handle).then(|| name(id)).flatten();
                    out.push_str(&rest[..=open]);
                    out.push_str(named.as_deref().unwrap_or(label));
                    out.push_str(LINK);
                    out.push_str(&id.to_string());
                    out.push(')');
                }
                (Some(open), None) => {
                    out.push_str(&rest[..open]);
                    out.push_str(&rest[open + 1..at]);
                }
                (None, _) => out.push_str(&rest[..=close]),
            }
            rest = &rest[close + 1..];
        }
        out.push_str(rest);
        out
    }
}

// ----------------------------------------------------------------------------
/// The id `text` is, in its `8-4-4-4-12` form.
fn id_at(text: &str) -> Option<Id> {
    let shaped = text.char_indices().all(|(i, c)| match i {
        8 | 13 | 18 | 23 => c == '-',
        _ => c.is_ascii_hexdigit(),
    });
    if shaped { Id::parse(text).ok() } else { None }
}

// ----------------------------------------------------------------------------
/// Whether `label` says no more than `handle`: "e7", "(e7)" or, as models
/// also write it, "transaction e7".
fn is_handle(label: &str, handle: &str) -> bool {
    let mut words = label
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty());
    words.next_back() == Some(handle.trim()) && words.count() < 2
}

// ----------------------------------------------------------------------------
/// Where the label of a link ending at the end of `text` opens: its `[`.
fn opening(text: &str) -> Option<usize> {
    let mut depth = 0;
    for (i, c) in text.char_indices().rev() {
        match c {
            ']' => depth += 1,
            '[' if depth == 0 => return Some(i),
            '[' => depth -= 1,
            '\n' if text[..i].ends_with('\n') => return None,
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "01a0e1cc-a24c-7490-82fe-e75669985b41";
    const B: &str = "01a0e1cc-a24c-7490-82fe-e75669985b42";

    // ------------------------------------------------------------------------
    fn no_name(_: Id) -> Option<String> {
        None
    }

    // ------------------------------------------------------------------------
    #[test]
    fn ids_become_handles_in_order_and_back() {
        let mut handles = Handles::default();
        let text = format!("See [the letter](id:{A}), from @{B}; again [it](id:{A}).");
        let shown = handles.for_model(&text);
        assert_eq!(
            shown,
            "See [the letter](id:e1), from @e2; again [it](id:e1)."
        );
        assert_eq!(handles.id("e2"), Some(Id::parse(B).unwrap()));
        assert_eq!(handles.of(Id::parse(A).unwrap()), "e1");
        let written = handles.for_vault(
            "Paid, as [the letter](id:e1) asks ([its sender](id:e2)).",
            no_name,
        );
        assert_eq!(
            written,
            format!("Paid, as [the letter](id:{A}) asks ([its sender](id:{B})).")
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_link_to_a_handle_or_id_never_shown_keeps_its_text() {
        let mut handles = Handles::default();
        handles.of(Id::parse(A).unwrap());
        let text = format!("[One](id:e1), [two](id:e44), [three](id:{B}), [four](id:{A}).");
        assert_eq!(
            handles.for_vault(&text, no_name),
            format!("[One](id:{A}), two, three, [four](id:{A}).")
        );
        assert_eq!(handles.id("e0"), None);
    }

    // ------------------------------------------------------------------------
    #[test]
    fn labels_may_hold_brackets_and_a_link_still_streaming_in_stays() {
        let mut handles = Handles::default();
        handles.of(Id::parse(A).unwrap());
        assert_eq!(
            handles.for_vault("[The [draft] lease](id:e1)", no_name),
            format!("[The [draft] lease](id:{A})")
        );
        assert_eq!(
            handles.for_vault("See [the lease](id:e", no_name),
            "See [the lease](id:e"
        );
        assert_eq!(
            handles.for_vault("odd ](id:e1) text", no_name),
            "odd ](id:e1) text"
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_label_that_is_only_the_handle_becomes_the_name() {
        let mut handles = Handles::default();
        let (a, b) = (Id::parse(A).unwrap(), Id::parse(B).unwrap());
        handles.of(a);
        handles.of(b);
        let name = |id: Id| (id == a).then(|| "Shady Pines".to_string());
        let named = format!("[Shady Pines](id:{A})");
        for label in ["e1", "(e1)", "transaction e1"] {
            let text = format!("[{label}](id:e1)");
            assert_eq!(handles.for_vault(&text, name), named, "{label}");
        }
        for label in ["the rent, transaction e1", "the rent", "e2"] {
            let text = format!("[{label}](id:e1)");
            let kept = format!("[{label}](id:{A})");
            assert_eq!(handles.for_vault(&text, name), kept);
        }
        assert_eq!(
            handles.for_vault("[e2](id:e2)", name),
            format!("[e2](id:{B})"),
            "no name for it"
        );
    }
}

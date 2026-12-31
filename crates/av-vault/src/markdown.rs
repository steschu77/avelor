//! Markdown -> HTML rendering for the WYSIWYG editor, a markdown body as
//! plain text ([`plain_text`]), and a markdown line as a plain title
//! ([`plain_title`]).
//!
//! [`to_html`] renders a markdown body into the editor's DOM
//! (`markdown.md#dom-contract`, `markdown.md#loading`); the reverse is the
//! webview's `serializeMarkdown`. This module's tests and
//! `app/static/editor/markdown.selftest.js` mirror each other
//! (`markdown.md#testing`), so anything added to the writer below needs its
//! counterpart in both.

use std::fmt::Write as _;

use pulldown_cmark::{Alignment, CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};

// ----------------------------------------------------------------------------
/// Render a markdown body (frontmatter already stripped) to editor HTML.
pub fn to_html(markdown: &str) -> String {
    let mut writer = Writer::default();
    for event in Parser::new_ext(markdown, options()) {
        writer.event(event);
    }
    writer.out
}

// ----------------------------------------------------------------------------
/// A markdown body as the words a search reads (`vault.md#search`): a line
/// per block, list item, table row and code line, the cells of a row joined
/// by " · "; link and image text without their URLs, no marks. Raw HTML
/// stays text, as the editor shows it.
pub fn plain_text(markdown: &str) -> String {
    let mut out = String::new();
    let mut first_cell = false;
    for event in Parser::new_ext(markdown, options()) {
        match event {
            Event::Text(text)
            | Event::Code(text)
            | Event::Html(text)
            | Event::InlineHtml(text)
            | Event::FootnoteReference(text)
            | Event::InlineMath(text)
            | Event::DisplayMath(text) => out.push_str(&text),
            Event::SoftBreak => out.push(' '),
            Event::HardBreak | Event::Rule => new_line(&mut out),
            Event::TaskListMarker(_) => {}
            Event::Start(Tag::TableHead | Tag::TableRow) => {
                new_line(&mut out);
                first_cell = true;
            }
            Event::Start(Tag::TableCell) => {
                if !first_cell {
                    out.push_str(" \u{b7} ");
                }
                first_cell = false;
            }
            Event::Start(tag) if !is_inline(&tag) => new_line(&mut out),
            Event::End(tag) if !is_inline_end(tag) => new_line(&mut out),
            Event::Start(_) | Event::End(_) => {}
        }
    }
    out.truncate(out.trim_end().len());
    out
}

// ----------------------------------------------------------------------------
/// End the line being written, unless it is empty.
fn new_line(out: &mut String) {
    if !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }
}

// ----------------------------------------------------------------------------
fn is_inline(tag: &Tag) -> bool {
    matches!(
        tag,
        Tag::Emphasis
            | Tag::Strong
            | Tag::Strikethrough
            | Tag::Superscript
            | Tag::Subscript
            | Tag::Link { .. }
            | Tag::Image { .. }
            | Tag::TableCell
    )
}

// ----------------------------------------------------------------------------
fn is_inline_end(tag: TagEnd) -> bool {
    matches!(
        tag,
        TagEnd::Emphasis
            | TagEnd::Strong
            | TagEnd::Strikethrough
            | TagEnd::Superscript
            | TagEnd::Subscript
            | TagEnd::Link
            | TagEnd::Image
            | TagEnd::TableCell
    )
}

// ----------------------------------------------------------------------------
/// How the parser reads one line of inline markdown: its text, and how many
/// spans of emphasis, strong emphasis, and strikethrough it finds. The HTML
/// conversion checks the delimiters it writes with it (`md_writer`).
pub(crate) fn read_inline(line: &str) -> (String, usize) {
    let mut text = String::new();
    let mut spans = 0;
    for event in Parser::new_ext(line, options()) {
        match event {
            Event::Text(t) => text.push_str(&t),
            Event::Start(Tag::Emphasis | Tag::Strong | Tag::Strikethrough) => spans += 1,
            _ => {}
        }
    }
    (text, spans)
}

// ----------------------------------------------------------------------------
/// `text`, markdown typed line by line, with each line break inside a block
/// a hard one, so that the lines stay lines; the rest as it is.
/// `plain_breaks` undoes it.
pub fn hard_breaks(text: &str) -> String {
    rewrite_breaks(text, |event| {
        matches!(event, Event::SoftBreak).then_some("  ")
    })
}

// ----------------------------------------------------------------------------
/// `markdown` with each hard break a plain line break, as text typed line by
/// line has it (`hard_breaks`).
pub fn plain_breaks(markdown: &str) -> String {
    rewrite_breaks(markdown, |event| {
        matches!(event, Event::HardBreak).then_some("")
    })
}

// ----------------------------------------------------------------------------
/// `markdown`, its lines ended by `\n`, with what stands before the newline
/// of each break `mark` answers for (a backslash, spaces) replaced by its
/// answer.
fn rewrite_breaks(markdown: &str, mark: impl Fn(&Event) -> Option<&'static str>) -> String {
    let markdown = markdown.replace("\r\n", "\n");
    let mut out = String::with_capacity(markdown.len());
    let mut done = 0;
    for (event, range) in Parser::new_ext(&markdown, options()).into_offset_iter() {
        let Some(mark) = mark(&event) else {
            continue;
        };
        let Some(newline) = markdown[range.start..].find('\n') else {
            continue;
        };
        out.push_str(&markdown[done..range.start]);
        out.push_str(mark);
        done = range.start + newline;
    }
    out.push_str(&markdown[done..]);
    out
}

// ----------------------------------------------------------------------------
/// The extensions the vault's markdown uses: tables, strikethrough, task
/// lists.
fn options() -> Options {
    Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS
}

// ----------------------------------------------------------------------------
#[derive(Default)]
struct Writer {
    out: String,
    /// Raw text of the code block or HTML block being collected; emitted as
    /// one escaped run with `<br>` line breaks when the block ends.
    block_text: Option<String>,
    /// The image being collected: (src, title, alt-so-far). Alt text arrives
    /// as ordinary events between `Start(Image)` and `End(Image)`.
    image: Option<(String, String, String)>,
    in_table_head: bool,
    table_alignments: Vec<Alignment>,
    table_col: usize,
}

impl Writer {
    // ------------------------------------------------------------------------
    fn event(&mut self, event: Event) {
        match event {
            Event::Start(tag) => self.start(tag),
            Event::End(tag) => self.end(tag),
            Event::Text(text) => self.text(&text),
            // In an image only the text matters (it becomes `alt`).
            Event::Code(code) if self.image.is_some() => self.text(&code),
            Event::HardBreak if self.image.is_some() => self.text(" "),
            Event::Code(code) => {
                self.out.push_str("<code>");
                escape_into(&mut self.out, &code);
                self.out.push_str("</code>");
            }
            // Raw HTML becomes visible text (markdown.md#loading).
            Event::Html(html) | Event::InlineHtml(html) => self.text(&html),
            Event::SoftBreak => self.text("\n"),
            Event::HardBreak => self.out.push_str("<br>"),
            Event::Rule => self.out.push_str("<hr>"),
            Event::TaskListMarker(checked) => self.out.push_str(if checked {
                r#"<input type="checkbox" checked disabled>"#
            } else {
                r#"<input type="checkbox" disabled>"#
            }),
            // Not enabled in `to_html`; degrade to their source form.
            Event::FootnoteReference(name) => self.text(&format!("[^{name}]")),
            Event::InlineMath(math) => self.text(&format!("${math}$")),
            Event::DisplayMath(math) => self.text(&format!("$${math}$$")),
        }
    }

    // ------------------------------------------------------------------------
    /// Text content: collected while inside a code/HTML block or an image,
    /// escaped straight into the output otherwise.
    fn text(&mut self, text: &str) {
        if let Some(buf) = &mut self.block_text {
            buf.push_str(text);
        } else if let Some((_, _, alt)) = &mut self.image {
            alt.push_str(text);
        } else {
            escape_into(&mut self.out, text);
        }
    }

    // ------------------------------------------------------------------------
    fn start(&mut self, tag: Tag) {
        // Inside an image only the text matters (it becomes `alt`).
        if self.image.is_some() {
            return;
        }
        match tag {
            Tag::Paragraph => self.out.push_str("<p>"),
            Tag::Heading { level, .. } => {
                self.out.push('<');
                self.out.push_str(heading_tag(level));
                self.out.push('>');
            }
            Tag::BlockQuote(_) => self.out.push_str("<blockquote>"),
            Tag::CodeBlock(kind) => {
                self.out.push_str("<pre");
                if let CodeBlockKind::Fenced(info) = kind {
                    let lang = info.split_whitespace().next().unwrap_or("");
                    if !lang.is_empty() {
                        self.attr("data-lang", lang);
                    }
                }
                self.out.push('>');
                self.block_text = Some(String::new());
            }
            Tag::HtmlBlock => {
                self.out.push_str("<p>");
                self.block_text = Some(String::new());
            }
            Tag::List(None) => self.out.push_str("<ul>"),
            Tag::List(Some(1)) => self.out.push_str("<ol>"),
            Tag::List(Some(start)) => {
                let _ = write!(self.out, "<ol start=\"{start}\">");
            }
            Tag::Item => self.out.push_str("<li>"),
            Tag::Table(alignments) => {
                self.table_alignments = alignments;
                self.out.push_str("<table>");
            }
            Tag::TableHead => {
                self.in_table_head = true;
                self.table_col = 0;
                self.out.push_str("<thead><tr>");
            }
            Tag::TableRow => {
                self.table_col = 0;
                self.out.push_str("<tr>");
            }
            Tag::TableCell => {
                self.out.push('<');
                self.out.push_str(self.cell_tag());
                let align = match self.table_alignments.get(self.table_col) {
                    Some(Alignment::Left) => Some("left"),
                    Some(Alignment::Center) => Some("center"),
                    Some(Alignment::Right) => Some("right"),
                    Some(Alignment::None) | None => None,
                };
                if let Some(align) = align {
                    self.attr("align", align);
                }
                self.out.push('>');
                self.table_col += 1;
            }
            Tag::Emphasis => self.out.push_str("<em>"),
            Tag::Strong => self.out.push_str("<strong>"),
            Tag::Strikethrough => self.out.push_str("<del>"),
            Tag::Superscript => self.out.push_str("<sup>"),
            Tag::Subscript => self.out.push_str("<sub>"),
            Tag::Link {
                dest_url, title, ..
            } => {
                self.out.push_str("<a");
                self.attr("href", &dest_url);
                if !title.is_empty() {
                    self.attr("title", &title);
                }
                self.out.push('>');
            }
            Tag::Image {
                dest_url, title, ..
            } => {
                self.image = Some((dest_url.to_string(), title.to_string(), String::new()));
            }
            // Not enabled in `to_html`.
            Tag::FootnoteDefinition(_)
            | Tag::MetadataBlock(_)
            | Tag::DefinitionList
            | Tag::DefinitionListTitle
            | Tag::DefinitionListDefinition => {}
        }
    }

    // ------------------------------------------------------------------------
    fn end(&mut self, tag: TagEnd) {
        if self.image.is_some() && tag != TagEnd::Image {
            return;
        }
        match tag {
            TagEnd::Paragraph => self.out.push_str("</p>"),
            TagEnd::Heading(level) => {
                self.out.push_str("</");
                self.out.push_str(heading_tag(level));
                self.out.push('>');
            }
            TagEnd::BlockQuote(_) => self.out.push_str("</blockquote>"),
            TagEnd::CodeBlock => {
                self.flush_block_text();
                self.out.push_str("</pre>");
            }
            TagEnd::HtmlBlock => {
                self.flush_block_text();
                self.out.push_str("</p>");
            }
            TagEnd::List(ordered) => self.out.push_str(if ordered { "</ol>" } else { "</ul>" }),
            TagEnd::Item => self.out.push_str("</li>"),
            TagEnd::Table => self.out.push_str("</tbody></table>"),
            TagEnd::TableHead => {
                self.in_table_head = false;
                self.out.push_str("</tr></thead><tbody>");
            }
            TagEnd::TableRow => self.out.push_str("</tr>"),
            TagEnd::TableCell => {
                self.out.push_str("</");
                self.out.push_str(self.cell_tag());
                self.out.push('>');
            }
            TagEnd::Emphasis => self.out.push_str("</em>"),
            TagEnd::Strong => self.out.push_str("</strong>"),
            TagEnd::Strikethrough => self.out.push_str("</del>"),
            TagEnd::Superscript => self.out.push_str("</sup>"),
            TagEnd::Subscript => self.out.push_str("</sub>"),
            TagEnd::Link => self.out.push_str("</a>"),
            TagEnd::Image => {
                if let Some((src, title, alt)) = self.image.take() {
                    self.out.push_str("<img");
                    self.attr("src", &src);
                    self.attr("alt", &alt);
                    if !title.is_empty() {
                        self.attr("title", &title);
                    }
                    self.out.push('>');
                }
            }
            TagEnd::FootnoteDefinition
            | TagEnd::MetadataBlock(_)
            | TagEnd::DefinitionList
            | TagEnd::DefinitionListTitle
            | TagEnd::DefinitionListDefinition => {}
        }
    }

    // ------------------------------------------------------------------------
    /// Emit the collected code/HTML block text: one trailing newline dropped
    /// (the fence's own line end), inner newlines as `<br>`, and a lone
    /// `<br>` for an empty block so contenteditable can place a caret in it.
    fn flush_block_text(&mut self) {
        let text = self.block_text.take().unwrap_or_default();
        let text = text.strip_suffix('\n').unwrap_or(&text);
        if text.is_empty() {
            self.out.push_str("<br>");
            return;
        }
        let mut escaped = String::with_capacity(text.len());
        escape_into(&mut escaped, text);
        self.out.push_str(&escaped.replace('\n', "<br>"));
    }

    // ------------------------------------------------------------------------
    fn cell_tag(&self) -> &'static str {
        if self.in_table_head { "th" } else { "td" }
    }

    // ------------------------------------------------------------------------
    fn attr(&mut self, name: &str, value: &str) {
        self.out.push(' ');
        self.out.push_str(name);
        self.out.push_str("=\"");
        escape_into(&mut self.out, value);
        self.out.push('"');
    }
}

// ----------------------------------------------------------------------------
fn heading_tag(level: HeadingLevel) -> &'static str {
    match level {
        HeadingLevel::H1 => "h1",
        HeadingLevel::H2 => "h2",
        HeadingLevel::H3 => "h3",
        HeadingLevel::H4 => "h4",
        HeadingLevel::H5 => "h5",
        HeadingLevel::H6 => "h6",
    }
}

// ----------------------------------------------------------------------------
/// Escape text for both element content and double-quoted attribute values.
fn escape_into(out: &mut String, text: &str) {
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(ch),
        }
    }
}

// ----------------------------------------------------------------------------
/// A title taken from the markdown `text` (a document without its own, a
/// scanned page): its first heading, else its first line, as plain text of at
/// most `max` characters. Only its first lines are looked at.
pub fn first_title(text: &str, max: usize) -> String {
    let says = |line: &&str| line.contains(char::is_alphanumeric);
    let mut lines = text.lines().map(str::trim).filter(says).take(20);
    let heading = lines.clone().find(|line| line.starts_with('#'));
    let line = heading.or_else(|| lines.next()).unwrap_or_default();
    // A table row's cells, as words.
    let line: Vec<&str> = line
        .split(['|', ' ', '\t'])
        .filter(|w| !w.is_empty())
        .collect();
    plain_title(&line.join(" "), max)
}

// ----------------------------------------------------------------------------
/// A title made of the markdown line `line` (a conversation's first line, a
/// scanned page's heading): without its block marker (`#`, `>`, `-`, `1.`, …)
/// and inline marks, cut at a word to at most `max` characters and an ellipsis.
pub fn plain_title(line: &str, max: usize) -> String {
    let line = line
        .trim()
        .trim_start_matches(|c: char| "#>*-+ ".contains(c));
    let line = match line.split_once(". ") {
        Some((number, rest))
            if !number.is_empty() && number.chars().all(|c| c.is_ascii_digit()) =>
        {
            rest
        }
        _ => line,
    };
    let line: String = line
        .chars()
        .filter(|c| !matches!(c, '*' | '_' | '`'))
        .collect();
    let line = line.trim();
    if line.chars().count() <= max {
        return line.to_string();
    }
    let cut: String = line.chars().take(max).collect();
    let cut = match cut.rfind(' ') {
        Some(space) if space > max / 2 => &cut[..space],
        _ => &cut,
    };
    format!(
        "{}\u{2026}",
        cut.trim_end_matches([' ', ',', '.', ';', ':'])
    )
}

// ----------------------------------------------------------------------------
#[cfg(test)]
mod tests {
    use super::*;

    // --- the editor's mapping table (mirrored in markdown.selftest.js) ---

    // ------------------------------------------------------------------------
    #[test]
    fn paragraphs() {
        assert_eq!(to_html("text"), "<p>text</p>");
        assert_eq!(to_html("a\n\nb\n"), "<p>a</p><p>b</p>");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn inline_emphasis_and_code() {
        assert_eq!(to_html("**text**"), "<p><strong>text</strong></p>");
        assert_eq!(to_html("__text__"), "<p><strong>text</strong></p>");
        assert_eq!(to_html("*text*"), "<p><em>text</em></p>");
        assert_eq!(to_html("_text_"), "<p><em>text</em></p>");
        assert_eq!(to_html("`text`"), "<p><code>text</code></p>");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn combined_emphasis() {
        // CommonMark (and pulldown-cmark) nest ***x*** as <em><strong>, the
        // editor produces <strong><em>. Both mean the same; the webview's
        // serializer writes either as ***text***.
        let html = to_html("***text***");
        assert!(
            html == "<p><em><strong>text</strong></em></p>"
                || html == "<p><strong><em>text</em></strong></p>",
            "got {html}"
        );
        assert_eq!(
            to_html("**_text_**"),
            "<p><strong><em>text</em></strong></p>"
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn headings() {
        assert_eq!(to_html("# text"), "<h1>text</h1>");
        assert_eq!(to_html("## text"), "<h2>text</h2>");
        assert_eq!(to_html("### text"), "<h3>text</h3>");
        assert_eq!(to_html("#### text"), "<h4>text</h4>");
        assert_eq!(to_html("###### text"), "<h6>text</h6>");
        // An empty heading (what the serializer writes for `<h2><br></h2>`).
        assert_eq!(to_html("##"), "<h2></h2>");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn bullet_list() {
        assert_eq!(to_html("- a\n- b"), "<ul><li>a</li><li>b</li></ul>");
        assert_eq!(to_html("* a\n* b"), "<ul><li>a</li><li>b</li></ul>");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn nested_lists_indented_to_marker_width() {
        assert_eq!(
            to_html("- a\n  - b"),
            "<ul><li>a<ul><li>b</li></ul></li></ul>"
        );
        assert_eq!(
            to_html("1. a\n   1. b"),
            "<ol><li>a<ol><li>b</li></ol></li></ol>"
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn blockquote_paragraphs() {
        assert_eq!(
            to_html("> a\n>\n> b"),
            "<blockquote><p>a</p><p>b</p></blockquote>"
        );
        assert_eq!(
            to_html("> a\n>\n> > b"),
            "<blockquote><p>a</p><blockquote><p>b</p></blockquote></blockquote>"
        );
        assert_eq!(
            to_html("> ## title"),
            "<blockquote><h2>title</h2></blockquote>"
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn fenced_code_block_is_bare_pre_with_br() {
        assert_eq!(
            to_html("```\nline one\nline two\n```"),
            "<pre>line one<br>line two</pre>"
        );
        assert_eq!(
            to_html("```rust\nfn x() {}\n```"),
            "<pre data-lang=\"rust\">fn x() {}</pre>"
        );
        assert_eq!(to_html("```\n```"), "<pre><br></pre>");
        // No escaping of markdown inside the fence, but HTML is escaped.
        assert_eq!(
            to_html("```\n**not bold** <b>\n```"),
            "<pre>**not bold** &lt;b&gt;</pre>"
        );
    }

    // --- editor DOM invariants ---

    // ------------------------------------------------------------------------
    #[test]
    fn no_whitespace_between_blocks() {
        let html = to_html("# Title\n\ntext\n\n- a\n\n> q\n");
        assert_eq!(
            html,
            "<h1>Title</h1><p>text</p><ul><li>a</li></ul><blockquote><p>q</p></blockquote>"
        );
        assert!(!html.contains(">\n<"));
    }

    // ------------------------------------------------------------------------
    #[test]
    fn empty_input_renders_nothing() {
        assert_eq!(to_html(""), "");
        assert_eq!(to_html("\n\n"), "");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn line_breaks() {
        assert_eq!(to_html("a  \nb"), "<p>a<br>b</p>");
        assert_eq!(to_html("a\\\nb"), "<p>a<br>b</p>");
        assert_eq!(to_html("a\nb"), "<p>a\nb</p>");
    }

    // --- safety ---

    // ------------------------------------------------------------------------
    #[test]
    fn lines_typed_one_by_one_stay_lines_and_come_back() {
        let text = "Milk\nEggs\n\n- *one*\n- two\n  more\n\n> a\n> b\n\n```\nx\ny\n```";
        let kept = hard_breaks(text);
        assert_eq!(
            kept,
            "Milk  \nEggs\n\n- *one*\n- two  \n  more\n\n> a  \n> b\n\n```\nx\ny\n```"
        );
        assert_eq!(plain_breaks(&kept), text);
        assert_eq!(plain_breaks("Milk\\\nEggs"), "Milk\nEggs");
        assert_eq!(hard_breaks("Milk\r\nEggs"), "Milk  \nEggs");
        assert_eq!(
            hard_breaks("Milk\nEggs\n"),
            crate::md_writer::plain_to_markdown("Milk\nEggs"),
            "the form the vault writes"
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn text_is_escaped() {
        assert_eq!(
            to_html("a & b < c > d \"e\""),
            "<p>a &amp; b &lt; c &gt; d &quot;e&quot;</p>"
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn raw_html_becomes_visible_text() {
        assert_eq!(
            to_html("x <b onclick=\"y\">bold</b> z"),
            "<p>x &lt;b onclick=&quot;y&quot;&gt;bold&lt;/b&gt; z</p>"
        );
        assert_eq!(
            to_html("<div>\nhi\n</div>\n"),
            "<p>&lt;div&gt;<br>hi<br>&lt;/div&gt;</p>"
        );
        assert_eq!(
            to_html("<script>alert(1)</script>"),
            "<p>&lt;script&gt;alert(1)&lt;/script&gt;</p>"
        );
    }

    // --- the rest of the mapping table: ordered, task and loose lists,
    // links and images, rules, strikethrough, tables ---

    // ------------------------------------------------------------------------
    #[test]
    fn ordered_lists() {
        assert_eq!(to_html("1. a\n2. b"), "<ol><li>a</li><li>b</li></ol>");
        assert_eq!(
            to_html("3. a\n4. b"),
            "<ol start=\"3\"><li>a</li><li>b</li></ol>"
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn task_list() {
        assert_eq!(
            to_html("- [x] done\n- [ ] open"),
            "<ul><li><input type=\"checkbox\" checked disabled>done</li>\
             <li><input type=\"checkbox\" disabled>open</li></ul>"
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn links_and_images() {
        assert_eq!(
            to_html("[t](http://x/?a=1&b=2 \"T\")"),
            "<p><a href=\"http://x/?a=1&amp;b=2\" title=\"T\">t</a></p>"
        );
        assert_eq!(
            to_html("![alt *text*](img.png \"T\")"),
            "<p><img src=\"img.png\" alt=\"alt text\" title=\"T\"></p>"
        );
        assert_eq!(
            to_html("![a `code`  \nand *more*](img.png)"),
            "<p><img src=\"img.png\" alt=\"a code and more\"></p>"
        );
        assert_eq!(
            to_html("<http://x>"),
            "<p><a href=\"http://x\">http://x</a></p>"
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn rule_and_strikethrough() {
        assert_eq!(to_html("a\n\n---\n\nb"), "<p>a</p><hr><p>b</p>");
        assert_eq!(to_html("~~x~~"), "<p><del>x</del></p>");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn table() {
        assert_eq!(
            to_html("| a | b | c |\n|---|:-:|--:|\n| 1 | 2 | 3 |"),
            "<table><thead><tr><th>a</th><th align=\"center\">b</th><th align=\"right\">c</th></tr></thead>\
             <tbody><tr><td>1</td><td align=\"center\">2</td><td align=\"right\">3</td></tr></tbody></table>"
        );
        // The serializer's own separator row and pipe escaping read back.
        assert_eq!(
            to_html("| a\\|b |\n| --- |\n"),
            "<table><thead><tr><th>a|b</th></tr></thead><tbody></tbody></table>"
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn loose_list_items_keep_paragraphs() {
        assert_eq!(
            to_html("- a\n\n- b"),
            "<ul><li><p>a</p></li><li><p>b</p></li></ul>"
        );
        assert_eq!(
            to_html("- a\n\n  b\n\n- c"),
            "<ul><li><p>a</p><p>b</p></li><li><p>c</p></li></ul>"
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_mark_beside_a_letter_needs_one_at_its_end() {
        // Why the serializer takes punctuation out of a mark there.
        assert_eq!(to_html("**Note:**text"), "<p>**Note:**text</p>");
        assert_eq!(to_html("text**(Note)**"), "<p>text**(Note)**</p>");
        assert_eq!(
            to_html("**Note**:text"),
            "<p><strong>Note</strong>:text</p>"
        );
        assert_eq!(to_html("**5** €x"), "<p><strong>5</strong> €x</p>");
    }

    // --- what the serializer's escaping must read back as ---

    // ------------------------------------------------------------------------
    #[test]
    fn escaped_literal_text_reads_back_as_plain_text() {
        // The webview's serializer escapes `\ ` * _ ~ [ ] <` everywhere and
        // a leading `# - + >` / `N.` at line start; every one of those must
        // come back as the literal character, not as markup.
        assert_eq!(
            to_html("a \\* b \\_ c \\~ d \\` e \\[ f \\] g \\\\ h \\< i"),
            "<p>a * b _ c ~ d ` e [ f ] g \\ h &lt; i</p>"
        );
        assert_eq!(to_html("\\# not a heading"), "<p># not a heading</p>");
        assert_eq!(to_html("\\- not a list"), "<p>- not a list</p>");
        assert_eq!(to_html("\\> not a quote"), "<p>&gt; not a quote</p>");
        assert_eq!(to_html("1\\. not a list"), "<p>1. not a list</p>");
        assert_eq!(to_html("a  \n\\- b"), "<p>a<br>- b</p>");
        assert_eq!(to_html("- \\- a"), "<ul><li>- a</li></ul>");
        assert_eq!(
            to_html("\\<script>alert(1)\\</script>"),
            "<p>&lt;script&gt;alert(1)&lt;/script&gt;</p>"
        );
        // Mid-sentence, none of these are escaped, and none need to be.
        assert_eq!(
            to_html("well-known, 5 > 3, a#b"),
            "<p>well-known, 5 &gt; 3, a#b</p>"
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn escaped_entities_and_underlines_read_back_as_text() {
        assert_eq!(
            to_html("AT&T, \\&copy; and \\&#35;"),
            "<p>AT&amp;T, &amp;copy; and &amp;#35;</p>"
        );
        // Under a line of text, `===` would make it a heading, a row of
        // dashes the head of a table.
        assert_eq!(to_html("a  \n\\==="), "<p>a<br>===</p>");
        assert_eq!(to_html("a  \n\\| - |"), "<p>a<br>| - |</p>");
        assert_eq!(to_html("## C \\#"), "<h2>C #</h2>");
        assert_eq!(
            to_html("Look\\![t](http://x)"),
            "<p>Look!<a href=\"http://x\">t</a></p>"
        );
        // An empty line inside a paragraph.
        assert_eq!(to_html("a  \n\\\nb"), "<p>a<br><br>b</p>");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn delimiters_longer_than_the_backticks_inside() {
        assert_eq!(to_html("``a`b``"), "<p><code>a`b</code></p>");
        assert_eq!(to_html("`` `a` ``"), "<p><code>`a`</code></p>");
        assert_eq!(to_html("`  a  `"), "<p><code> a </code></p>");
        assert_eq!(to_html("````\na\n```\nb\n````"), "<pre>a<br>```<br>b</pre>");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn targets_and_titles_as_the_serializer_writes_them() {
        assert_eq!(
            to_html("[t](<http://x/a b>)"),
            "<p><a href=\"http://x/a b\">t</a></p>"
        );
        assert_eq!(
            to_html("[t](<http://x/a(b>)"),
            "<p><a href=\"http://x/a(b\">t</a></p>"
        );
        assert_eq!(
            to_html("[t](http://x/a_(b))"),
            "<p><a href=\"http://x/a_(b)\">t</a></p>"
        );
        assert_eq!(
            to_html("![a\\]b](x.png \"say \\\"hi\\\"\")"),
            "<p><img src=\"x.png\" alt=\"a]b\" title=\"say &quot;hi&quot;\"></p>"
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn list_items_hold_other_blocks() {
        assert_eq!(
            to_html("- a\n\n  - b\n\n  c"),
            "<ul><li><p>a</p><ul><li>b</li></ul><p>c</p></li></ul>"
        );
        assert_eq!(
            to_html("- a\n  ```sh\n  x\n\n  y\n  ```\n- b"),
            "<ul><li>a<pre data-lang=\"sh\">x<br><br>y</pre></li><li>b</li></ul>"
        );
        assert_eq!(
            to_html("- a\n  > q"),
            "<ul><li>a<blockquote><p>q</p></blockquote></li></ul>"
        );
        // Without the blank line the `-` would make `a` a heading, and the
        // `3.` would go on with its paragraph.
        assert_eq!(
            to_html("- a\n\n  - "),
            "<ul><li><p>a</p><ul><li></li></ul></li></ul>"
        );
        assert_eq!(
            to_html("- a\n\n  3. b"),
            "<ul><li><p>a</p><ol start=\"3\"><li>b</li></ol></li></ul>"
        );
        assert_eq!(
            to_html("- [x] a\n\n- [ ] b"),
            "<ul><li><p><input type=\"checkbox\" checked disabled>a</p></li>\
             <li><p><input type=\"checkbox\" disabled>b</p></li></ul>"
        );
        assert_eq!(
            to_html("- [ ] \n  ```\n  x\n  ```"),
            "<ul><li><input type=\"checkbox\" disabled><pre>x</pre></li></ul>"
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_plain_title_drops_the_marks_and_is_cut_at_a_word() {
        assert_eq!(
            plain_title("## The *quarterly* report", 40),
            "The quarterly report"
        );
        assert_eq!(plain_title("> - 1. `Step` one", 40), "Step one");
        assert_eq!(plain_title("3.5 kg of flour", 40), "3.5 kg of flour");
        assert_eq!(
            plain_title("The quick brown fox jumps over the lazy dog", 20),
            "The quick brown fox\u{2026}"
        );
        assert_eq!(
            plain_title("Supercalifragilistic", 10),
            "Supercalif\u{2026}"
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn plain_text_has_a_line_per_block() {
        assert_eq!(
            plain_text("# Title\n\nOne\ntwo\n\n> quoted\n\n---\n\nafter"),
            "Title\nOne two\nquoted\nafter"
        );
        assert_eq!(plain_text("a  \nb"), "a\nb");
        assert_eq!(plain_text(""), "");
        assert_eq!(plain_text("\n\n"), "");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn plain_text_has_a_line_per_item_without_markers() {
        assert_eq!(
            plain_text("- [x] done\n- [ ] open\n  - nested\n\n1. first"),
            "done\nopen\nnested\nfirst"
        );
        assert_eq!(plain_text("- a\n\n- b"), "a\nb");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn plain_text_joins_a_table_row_cells() {
        assert_eq!(
            plain_text("| Item | Price |\n|---|--:|\n| Tyre | 89 |\n| Oil | 12 |"),
            "Item \u{b7} Price\nTyre \u{b7} 89\nOil \u{b7} 12"
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn plain_text_keeps_the_words_not_the_marks_or_urls() {
        assert_eq!(
            plain_text("**Bold**, *em*, ~~old~~ and `code`: [the site](http://x/a \"T\")"),
            "Bold, em, old and code: the site"
        );
        assert_eq!(
            plain_text("![a scanned *page*](scan.png)"),
            "a scanned page"
        );
        assert_eq!(
            plain_text("```\nline one\nline two\n```"),
            "line one\nline two"
        );
        assert_eq!(plain_text("x <b>bold</b> z"), "x <b>bold</b> z");
    }
}

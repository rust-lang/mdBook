use self::take_lines::{
    take_anchored_lines, take_lines, take_rustdoc_include_anchored_lines,
    take_rustdoc_include_lines,
};
use anyhow::{Context, Result};
use link_params::IncludeLinksParams;
use mdbook_core::book::{Book, BookItem};
use mdbook_core::static_regex;
use mdbook_core::utils::fs;
use mdbook_preprocessor::{Preprocessor, PreprocessorContext};
use regex::{CaptureMatches, Captures};
use std::ops::{Bound, Range, RangeBounds, RangeFrom, RangeFull, RangeTo};
use std::path::{Path, PathBuf};
use tracing::{error, warn};

mod link_params;
mod take_lines;

const ESCAPE_CHAR: char = '\\';
const MAX_LINK_NESTED_DEPTH: usize = 10;

/// A preprocessor for expanding helpers in a chapter. Supported helpers are:
///
/// - `{{# include}}` - Insert an external file of any type. Include the whole file, only particular
///   lines, or only between the specified anchors.
/// - `{{# rustdoc_include}}` - Insert an external Rust file, showing the particular lines
///   specified or the lines between specified anchors, and include the rest of the file behind `#`.
///   This hides the lines from initial display but shows them when the reader expands the code
///   block and provides them to Rustdoc for testing.
/// - `{{# playground}}` - Insert runnable Rust files
/// - `{{# title}}` - Override \<title\> of a webpage.
#[derive(Default)]
#[non_exhaustive]
pub struct LinkPreprocessor;

impl LinkPreprocessor {
    /// Name of this preprocessor.
    pub const NAME: &'static str = "links";

    /// Create a new `LinkPreprocessor`.
    pub fn new() -> Self {
        LinkPreprocessor
    }
}

impl Preprocessor for LinkPreprocessor {
    fn name(&self) -> &str {
        Self::NAME
    }

    fn run(&self, ctx: &PreprocessorContext, mut book: Book) -> Result<Book> {
        let config_key = format!("preprocessor.{}.warn-on-link-error", Self::NAME);
        let warn_on_link_error = ctx
            .config
            .get(&config_key)
            .with_context(|| format!("expected bool for `{config_key}`"))?
            .unwrap_or(false);

        let src_dir = ctx.root.join(&ctx.config.book.src);

        let mut failed = false;
        book.for_each_mut(|section: &mut BookItem| {
            if let BookItem::Chapter(ref mut ch) = *section {
                if let Some(ref chapter_path) = ch.path {
                    let base = chapter_path
                        .parent()
                        .map(|dir| src_dir.join(dir))
                        .expect("All book items have a parent");

                    let mut chapter_title = ch.name.clone();
                    ch.content = replace_all(
                        &ch.content,
                        base,
                        chapter_path,
                        0,
                        &mut chapter_title,
                        warn_on_link_error,
                    )
                    .unwrap_or_else(|err| {
                        failed = true;
                        err.content
                    });
                    if chapter_title != ch.name {
                        ctx.chapter_titles
                            .borrow_mut()
                            .insert(chapter_path.clone(), chapter_title);
                    }
                }
            }
        });

        if failed {
            let msg = "One or more include links could not be resolved, see earlier log entries for details";
            if !warn_on_link_error {
                anyhow::bail!("{msg} (set `{config_key} = true` to only warn)");
            }
            warn!("{msg}");
        }

        Ok(book)
    }
}

/// Indicates an error resolving a link, contains the partially resolved content.
#[derive(Debug)]
struct ReplaceError {
    content: String,
}

fn replace_all<P1, P2>(
    s: &str,
    path: P1,
    source: P2,
    depth: usize,
    chapter_title: &mut String,
    warn_on_link_error: bool,
) -> std::result::Result<String, ReplaceError>
where
    P1: AsRef<Path>,
    P2: AsRef<Path>,
{
    // When replacing one thing in a string by something with a different length,
    // the indices after that will not correspond,
    // we therefore have to store the difference to correct this
    let path = path.as_ref();
    let source = source.as_ref();
    let mut previous_end_index = 0;
    let mut replaced = String::new();
    let mut failed = false;

    for link in find_links(s) {
        replaced.push_str(&s[previous_end_index..link.start_index]);

        match link.render_with_path(path, chapter_title) {
            Ok(new_content) => {
                if depth < MAX_LINK_NESTED_DEPTH {
                    // use split('\n') instead of lines because we DON'T
                    // want the last \n to be removed
                    // Otherwise includes starting a new line would be prefixed
                    // by the preceding line
                    let prefix = replaced.split('\n').last().unwrap_or("");
                    let raw_new_content = if let Some(file) = link.link_type.included_file() {
                        // use the included file as the source
                        replace_all(
                            &new_content,
                            return_relative_path(path, file),
                            source.with_file_name(file), // with_file_name to stay relative to source dir
                            depth + 1,
                            chapter_title,
                            warn_on_link_error,
                        )
                        .unwrap_or_else(|err| {
                            warn!(
                                "Included from \"{}\" in \"{}\"",
                                link.link_text,
                                source.display()
                            );
                            failed = true;
                            err.content
                        })
                    } else {
                        new_content
                    };
                    // use lines instead of split('\n') because we DO
                    // want the last \n to be removed
                    // Otherwise inlined includes would fail
                    let prefixed_new_content = raw_new_content
                        .lines()
                        .collect::<Vec<_>>()
                        .join(&format!("\n{prefix}"));
                    replaced.push_str(&prefixed_new_content);
                } else {
                    let msg = format!(
                        "Stack depth exceeded for \"{}\" in \"{}\". Check for cyclic includes",
                        link.link_text,
                        source.display()
                    );
                    if warn_on_link_error {
                        warn!("{msg}")
                    } else {
                        error!("{msg}")
                    }
                    failed = true;
                }
                previous_end_index = link.end_index;
            }
            Err(e) => {
                let mut msg = format!(
                    "Error updating \"{}\" in \"{}\": {}",
                    link.link_text,
                    source.display(),
                    e
                );
                if e.chain().count() > 1 {
                    msg = format!("{msg}: {}", e.root_cause());
                }
                if warn_on_link_error {
                    warn!("{msg}")
                } else {
                    error!("{msg}")
                }
                failed = true;

                // This should make sure we include the raw `{{# ... }}` snippet
                // in the page content if there are any errors.
                previous_end_index = link.start_index;
            }
        }
    }

    replaced.push_str(&s[previous_end_index..]);
    if failed {
        Err(ReplaceError { content: replaced })
    } else {
        Ok(replaced)
    }
}

#[derive(PartialEq, Debug, Clone)]
enum LinkType<'a> {
    Escaped,
    Include(PathBuf, RangeOrAnchor, IncludeLinksParams),
    Playground(PathBuf, Vec<&'a str>),
    RustdocInclude(PathBuf, RangeOrAnchor, IncludeLinksParams),
    Title(&'a str),
    Invalid(String),
}

#[derive(PartialEq, Debug, Clone)]
enum RangeOrAnchor {
    Range(LineRange),
    Anchor(String),
}

// A range of lines specified with some include directive.
#[derive(PartialEq, Debug, Clone)]
enum LineRange {
    Range(Range<usize>),
    RangeFrom(RangeFrom<usize>),
    RangeTo(RangeTo<usize>),
    RangeFull(RangeFull),
}

impl RangeBounds<usize> for LineRange {
    fn start_bound(&self) -> Bound<&usize> {
        match self {
            LineRange::Range(r) => r.start_bound(),
            LineRange::RangeFrom(r) => r.start_bound(),
            LineRange::RangeTo(r) => r.start_bound(),
            LineRange::RangeFull(r) => r.start_bound(),
        }
    }

    fn end_bound(&self) -> Bound<&usize> {
        match self {
            LineRange::Range(r) => r.end_bound(),
            LineRange::RangeFrom(r) => r.end_bound(),
            LineRange::RangeTo(r) => r.end_bound(),
            LineRange::RangeFull(r) => r.end_bound(),
        }
    }
}

impl From<Range<usize>> for LineRange {
    fn from(r: Range<usize>) -> LineRange {
        LineRange::Range(r)
    }
}

impl From<RangeFrom<usize>> for LineRange {
    fn from(r: RangeFrom<usize>) -> LineRange {
        LineRange::RangeFrom(r)
    }
}

impl From<RangeTo<usize>> for LineRange {
    fn from(r: RangeTo<usize>) -> LineRange {
        LineRange::RangeTo(r)
    }
}

impl From<RangeFull> for LineRange {
    fn from(r: RangeFull) -> LineRange {
        LineRange::RangeFull(r)
    }
}

impl<'a> LinkType<'a> {
    fn included_file(&self) -> Option<&Path> {
        match self {
            LinkType::Escaped | LinkType::Invalid(_) => None,
            LinkType::Include(p, _, _) => Some(p),
            LinkType::Playground(p, _) => Some(p),
            LinkType::RustdocInclude(p, _, _) => Some(p),
            LinkType::Title(_) => None,
        }
    }
}
fn return_relative_path<P: AsRef<Path>>(base: P, relative: P) -> PathBuf {
    base.as_ref()
        .join(relative)
        .parent()
        .expect("Included file should not be /")
        .to_path_buf()
}

fn parse_range_or_anchor(parts: Option<&str>) -> RangeOrAnchor {
    let mut parts = parts.unwrap_or("").splitn(3, ':').fuse();

    let next_element = parts.next();
    let start = if let Some(value) = next_element.and_then(|s| s.parse::<usize>().ok()) {
        // subtract 1 since line numbers usually begin with 1
        Some(value.saturating_sub(1))
    } else if let Some("") = next_element {
        None
    } else if let Some(anchor) = next_element {
        return RangeOrAnchor::Anchor(String::from(anchor));
    } else {
        None
    };

    let end = parts.next();
    // If `end` is empty string or any other value that can't be parsed as a usize, treat this
    // include as a range with only a start bound. However, if end isn't specified, include only
    // the single line specified by `start`.
    let end = end.map(|s| s.parse::<usize>());

    match (start, end) {
        (Some(start), Some(Ok(end))) => RangeOrAnchor::Range(LineRange::from(start..end)),
        (Some(start), Some(Err(_))) => RangeOrAnchor::Range(LineRange::from(start..)),
        (Some(start), None) => RangeOrAnchor::Range(LineRange::from(start..start + 1)),
        (None, Some(Ok(end))) => RangeOrAnchor::Range(LineRange::from(..end)),
        (None, None) | (None, Some(Err(_))) => RangeOrAnchor::Range(LineRange::from(RangeFull)),
    }
}

/// Parses the path inside a quoted include argument: `after_quote` starts
/// right after the opening `"` (the caller strips it).
fn parse_quoted_path(after_quote: &str) -> Result<(PathBuf, &str), &'static str> {
    let mut path = String::new();
    let mut chars = after_quote.char_indices();
    let mut closed = false;
    let mut end_index = 0;

    while let Some((idx, ch)) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                // Only `\"` and `\\` are escape sequences.
                Some((_, '"')) => path.push('"'),
                Some((_, '\\')) => path.push('\\'),
                // Any other `\X` (e.g. `\t`, `\n`, Windows `\U`) preserves
                // the backslash as a literal path character.
                Some((_, other)) => {
                    path.push('\\');
                    path.push(other);
                }
                None => return Err("unclosed quote in path"),
            }
        } else if ch == '"' {
            closed = true;
            end_index = idx + 1;
            break;
        } else {
            path.push(ch);
        }
    }

    if closed {
        Ok((PathBuf::from(path), &after_quote[end_index..]))
    } else {
        Err("unclosed quote in path")
    }
}

/// Parse a path that may be quoted (for paths with spaces) or unquoted
/// (backward-compatible split on whitespace).
fn parse_quoted_or_plain<F>(raw: &str, constructor: F) -> Option<LinkType<'static>>
where
    F: FnOnce(PathBuf, RangeOrAnchor, IncludeLinksParams) -> LinkType<'static>,
{
    let trimmed = raw.trim();
    if let Some(quoted) = trimmed.strip_prefix('"') {
        match parse_quoted_path(quoted) {
            Ok((path, after)) => {
                let after = after.trim_start();
                let mut all_params = after.split_whitespace();

                let range_or_anchor = if after.starts_with(":") {
                    let range_param = all_params.next().and_then(|param| param.strip_prefix(':'));
                    parse_range_or_anchor(range_param)
                } else {
                    parse_range_or_anchor(None)
                };

                match IncludeLinksParams::parse(all_params) {
                    Ok(params) => Some(constructor(path, range_or_anchor, params)),
                    Err(e) => Some(LinkType::Invalid(e)),
                }
            }
            Err(err) => Some(LinkType::Invalid(err.to_string())),
        }
    } else {
        let mut path_props = trimmed.split_whitespace();
        let file_arg = path_props.next()?;
        let mut parts = file_arg.splitn(2, ':');
        let path = parts.next().unwrap().into();
        let range_or_anchor = parse_range_or_anchor(parts.next());

        match IncludeLinksParams::parse(path_props) {
            Ok(params) => Some(constructor(path, range_or_anchor, params)),
            Err(e) => Some(LinkType::Invalid(e)),
        }
    }
}

fn parse_include_path(path: &str) -> Option<LinkType<'static>> {
    parse_quoted_or_plain(path, LinkType::Include)
}

fn parse_rustdoc_include_path(path: &str) -> Option<LinkType<'static>> {
    parse_quoted_or_plain(path, LinkType::RustdocInclude)
}

fn parse_playground_args<'a>(rest: &'a str) -> Option<LinkType<'a>> {
    let trimmed = rest.trim_start();
    if let Some(quoted) = trimmed.strip_prefix('"') {
        match parse_quoted_path(quoted) {
            Ok((path, after)) => {
                let props: Vec<&'a str> = after.split_whitespace().collect();
                Some(LinkType::Playground(path, props))
            }
            Err(err) => Some(LinkType::Invalid(err.to_string())),
        }
    } else {
        let mut path_props = trimmed.split_whitespace();
        let file_arg = path_props.next()?;
        let props: Vec<&'a str> = path_props.collect();
        Some(LinkType::Playground(file_arg.into(), props))
    }
}

#[derive(PartialEq, Debug, Clone)]
struct Link<'a> {
    start_index: usize,
    end_index: usize,
    link_type: LinkType<'a>,
    link_text: &'a str,
}

impl<'a> Link<'a> {
    fn from_capture(cap: Captures<'a>) -> Option<Link<'a>> {
        let link_type = match (cap.get(0), cap.get(1), cap.get(2)) {
            (_, Some(link_kind), Some(title)) if link_kind.as_str() == "title" => {
                Some(LinkType::Title(title.as_str()))
            }
            (_, Some(link_kind), Some(rest)) if link_kind.as_str() == "include" => {
                parse_include_path(rest.as_str())
            }
            (_, Some(link_kind), Some(rest)) if link_kind.as_str() == "rustdoc_include" => {
                parse_rustdoc_include_path(rest.as_str())
            }
            (_, Some(link_kind), Some(rest)) if link_kind.as_str() == "playground" => {
                parse_playground_args(rest.as_str())
            }
            (_, Some(link_kind), Some(rest)) if link_kind.as_str() == "playpen" => {
                warn!(
                    "the {{{{#playpen}}}} expression has been \
                    renamed to {{{{#playground}}}}, \
                    please update your book to use the new name"
                );
                parse_playground_args(rest.as_str())
            }
            (Some(mat), None, None) if mat.as_str().starts_with(ESCAPE_CHAR) => {
                Some(LinkType::Escaped)
            }
            _ => None,
        };

        link_type.and_then(|lnk_type| {
            cap.get(0).map(|mat| Link {
                start_index: mat.start(),
                end_index: mat.end(),
                link_type: lnk_type,
                link_text: mat.as_str(),
            })
        })
    }

    fn render_with_path<P: AsRef<Path>>(
        &self,
        base: P,
        chapter_title: &mut String,
    ) -> Result<String> {
        let base = base.as_ref();
        match self.link_type {
            LinkType::Invalid(ref msg) => anyhow::bail!("{msg}"),
            // omit the escape char
            LinkType::Escaped => Ok(self.link_text[1..].to_owned()),
            LinkType::Include(ref pat, ref range_or_anchor, ref params) => {
                let target = base.join(pat);

                fs::read_to_string(&target)
                    .map(|s| match range_or_anchor {
                        RangeOrAnchor::Range(range) => take_lines(&s, range.clone(), params),
                        RangeOrAnchor::Anchor(anchor) => take_anchored_lines(&s, anchor, params),
                    })
                    .with_context(|| {
                        format!(
                            "could not read file for link \"{}\" (\"{}\")",
                            self.link_text,
                            target.display(),
                        )
                    })
            }
            LinkType::RustdocInclude(ref pat, ref range_or_anchor, ref params) => {
                let target = base.join(pat);

                fs::read_to_string(&target)
                    .map(|s| match range_or_anchor {
                        RangeOrAnchor::Range(range) => {
                            take_rustdoc_include_lines(&s, range.clone(), params)
                        }
                        RangeOrAnchor::Anchor(anchor) => {
                            take_rustdoc_include_anchored_lines(&s, anchor, params)
                        }
                    })
                    .with_context(|| {
                        format!(
                            "could not read file for link \"{}\" (\"{}\")",
                            self.link_text,
                            target.display(),
                        )
                    })
            }
            LinkType::Playground(ref pat, ref attrs) => {
                let target = base.join(pat);

                let mut contents = fs::read_to_string(&target).with_context(|| {
                    format!(
                        "could not read file for link \"{}\" (\"{}\")",
                        self.link_text,
                        target.display()
                    )
                })?;
                let ftype = if !attrs.is_empty() { "rust," } else { "rust" };
                if !contents.ends_with('\n') {
                    contents.push('\n');
                }
                Ok(format!(
                    "```{}{}\n{}```\n",
                    ftype,
                    attrs.join(","),
                    contents
                ))
            }
            LinkType::Title(title) => {
                *chapter_title = title.to_owned();
                Ok(String::new())
            }
        }
    }
}

struct LinkIter<'a>(CaptureMatches<'a, 'a>);

impl<'a> Iterator for LinkIter<'a> {
    type Item = Link<'a>;
    fn next(&mut self) -> Option<Link<'a>> {
        for cap in &mut self.0 {
            if let Some(inc) = Link::from_capture(cap) {
                return Some(inc);
            }
        }
        None
    }
}

fn find_links(contents: &str) -> LinkIter<'_> {
    static_regex!(
        LINK,
        r"(?x)              # insignificant whitespace mode
        \\\{\{\#.*\}\}      # match escaped link
        |                   # or
        \{\{\s*             # link opening parens and whitespace
        \#([a-zA-Z0-9_]+)   # link type
        \s+                 # separating whitespace
        ([^}]+)             # link target path and space separated properties
        \}\}                # link closing parens"
    );

    LinkIter(LINK.captures_iter(contents))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_replace_all_escaped() {
        let start = r"
        Some text over here.
        ```hbs
        \{{#include file.rs}} << an escaped link!
        ```";
        let end = r"
        Some text over here.
        ```hbs
        {{#include file.rs}} << an escaped link!
        ```";
        let mut chapter_title = "test_replace_all_escaped".to_owned();
        assert_eq!(
            replace_all(start, "", "", 0, &mut chapter_title, false).unwrap(),
            end
        );
    }

    #[test]
    fn test_set_chapter_title() {
        let start = r"{{#title My Title}}
        # My Chapter
        ";
        let end = r"
        # My Chapter
        ";
        let mut chapter_title = "test_set_chapter_title".to_owned();
        assert_eq!(
            replace_all(start, "", "", 0, &mut chapter_title, false).unwrap(),
            end
        );
        assert_eq!(chapter_title, "My Title");
    }

    #[test]
    fn test_find_links_no_link() {
        let s = "Some random text without link...";
        assert!(find_links(s).collect::<Vec<_>>() == vec![]);
    }

    #[test]
    fn test_find_links_partial_link() {
        let s = "Some random text with {{#playground...";
        assert!(find_links(s).collect::<Vec<_>>() == vec![]);
        let s = "Some random text with {{#include...";
        assert!(find_links(s).collect::<Vec<_>>() == vec![]);
        let s = "Some random text with \\{{#include...";
        assert!(find_links(s).collect::<Vec<_>>() == vec![]);
    }

    #[test]
    fn test_find_links_empty_link() {
        let s = "Some random text with {{#playground}} and {{#playground   }} {{}} {{#}}...";
        assert!(find_links(s).collect::<Vec<_>>() == vec![]);
    }

    #[test]
    fn test_find_links_unknown_link_type() {
        let s = "Some random text with {{#playgroundz ar.rs}} and {{#incn}} {{baz}} {{#bar}}...";
        assert!(find_links(s).collect::<Vec<_>>() == vec![]);
    }

    #[test]
    fn test_find_links_simple_link() {
        let s = "Some random text with {{#playground file.rs}} and {{#playground test.rs }}...";

        let res = find_links(s).collect::<Vec<_>>();
        println!("\nOUTPUT: {res:?}\n");

        assert_eq!(
            res,
            vec![
                Link {
                    start_index: 22,
                    end_index: 45,
                    link_type: LinkType::Playground(PathBuf::from("file.rs"), vec![]),
                    link_text: "{{#playground file.rs}}",
                },
                Link {
                    start_index: 50,
                    end_index: 74,
                    link_type: LinkType::Playground(PathBuf::from("test.rs"), vec![]),
                    link_text: "{{#playground test.rs }}",
                },
            ]
        );
    }

    #[test]
    fn test_find_links_with_special_characters() {
        let s = "Some random text with {{#playground foo-bar\\baz/_c++.rs}}...";

        let res = find_links(s).collect::<Vec<_>>();
        println!("\nOUTPUT: {res:?}\n");

        assert_eq!(
            res,
            vec![Link {
                start_index: 22,
                end_index: 57,
                link_type: LinkType::Playground(PathBuf::from("foo-bar\\baz/_c++.rs"), vec![]),
                link_text: "{{#playground foo-bar\\baz/_c++.rs}}",
            },]
        );
    }

    #[test]
    fn test_find_links_with_range() {
        let s = "Some random text with {{#include file.rs:10:20}}...";
        let res = find_links(s).collect::<Vec<_>>();
        println!("\nOUTPUT: {res:?}\n");
        assert_eq!(
            res,
            vec![Link {
                start_index: 22,
                end_index: 48,
                link_type: LinkType::Include(
                    PathBuf::from("file.rs"),
                    RangeOrAnchor::Range(LineRange::from(9..20)),
                    Default::default(),
                ),
                link_text: "{{#include file.rs:10:20}}",
            }]
        );
    }

    #[test]
    fn test_find_links_with_line_number() {
        let s = "Some random text with {{#include file.rs:10}}...";
        let res = find_links(s).collect::<Vec<_>>();
        println!("\nOUTPUT: {res:?}\n");
        assert_eq!(
            res,
            vec![Link {
                start_index: 22,
                end_index: 45,
                link_type: LinkType::Include(
                    PathBuf::from("file.rs"),
                    RangeOrAnchor::Range(LineRange::from(9..10)),
                    Default::default(),
                ),
                link_text: "{{#include file.rs:10}}",
            }]
        );
    }

    #[test]
    fn test_find_links_with_from_range() {
        let s = "Some random text with {{#include file.rs:10:}}...";
        let res = find_links(s).collect::<Vec<_>>();
        println!("\nOUTPUT: {res:?}\n");
        assert_eq!(
            res,
            vec![Link {
                start_index: 22,
                end_index: 46,
                link_type: LinkType::Include(
                    PathBuf::from("file.rs"),
                    RangeOrAnchor::Range(LineRange::from(9..)),
                    Default::default(),
                ),
                link_text: "{{#include file.rs:10:}}",
            }]
        );
    }

    #[test]
    fn test_find_links_with_to_range() {
        let s = "Some random text with {{#include file.rs::20}}...";
        let res = find_links(s).collect::<Vec<_>>();
        println!("\nOUTPUT: {res:?}\n");
        assert_eq!(
            res,
            vec![Link {
                start_index: 22,
                end_index: 46,
                link_type: LinkType::Include(
                    PathBuf::from("file.rs"),
                    RangeOrAnchor::Range(LineRange::from(..20)),
                    Default::default(),
                ),
                link_text: "{{#include file.rs::20}}",
            }]
        );
    }

    #[test]
    fn test_find_links_with_full_range() {
        let s = "Some random text with {{#include file.rs::}}...";
        let res = find_links(s).collect::<Vec<_>>();
        println!("\nOUTPUT: {res:?}\n");
        assert_eq!(
            res,
            vec![Link {
                start_index: 22,
                end_index: 44,
                link_type: LinkType::Include(
                    PathBuf::from("file.rs"),
                    RangeOrAnchor::Range(LineRange::from(..)),
                    Default::default(),
                ),
                link_text: "{{#include file.rs::}}",
            }]
        );
    }

    #[test]
    fn test_find_links_with_no_range_specified() {
        let s = "Some random text with {{#include file.rs}}...";
        let res = find_links(s).collect::<Vec<_>>();
        println!("\nOUTPUT: {res:?}\n");
        assert_eq!(
            res,
            vec![Link {
                start_index: 22,
                end_index: 42,
                link_type: LinkType::Include(
                    PathBuf::from("file.rs"),
                    RangeOrAnchor::Range(LineRange::from(..)),
                    Default::default(),
                ),
                link_text: "{{#include file.rs}}",
            }]
        );
    }

    #[test]
    fn test_find_links_with_space_in_path() {
        let s = "Some random text with {{#include \"fila a.md\"}}...";
        let res = find_links(s).collect::<Vec<_>>();
        assert_eq!(
            res,
            vec![Link {
                start_index: 22,
                end_index: 46,
                link_type: LinkType::Include(
                    PathBuf::from("fila a.md"),
                    RangeOrAnchor::Range(LineRange::from(..)),
                    Default::default(),
                ),
                link_text: "{{#include \"fila a.md\"}}",
            }]
        );
    }

    #[test]
    fn test_find_links_with_space_in_path_and_range() {
        let s = "Some random text with {{#include \"fila a.md\":1:2}}...";
        let res = find_links(s).collect::<Vec<_>>();
        assert_eq!(
            res,
            vec![Link {
                start_index: 22,
                end_index: 50,
                link_type: LinkType::Include(
                    PathBuf::from("fila a.md"),
                    RangeOrAnchor::Range(LineRange::from(0..2)),
                    Default::default(),
                ),
                link_text: "{{#include \"fila a.md\":1:2}}",
            }]
        );
    }

    #[test]
    fn test_find_links_rustdoc_include_with_space_in_path() {
        let s = "Some random text with {{#rustdoc_include \"fila a.rs\"}}...";
        let res = find_links(s).collect::<Vec<_>>();
        assert_eq!(
            res,
            vec![Link {
                start_index: 22,
                end_index: 54,
                link_type: LinkType::RustdocInclude(
                    PathBuf::from("fila a.rs"),
                    RangeOrAnchor::Range(LineRange::from(..)),
                    Default::default(),
                ),
                link_text: "{{#rustdoc_include \"fila a.rs\"}}",
            }]
        );
    }

    #[test]
    fn test_find_links_rustdoc_include_with_space_in_path_and_range() {
        let s = "Some random text with {{#rustdoc_include \"fila a.rs\":1:5}}...";
        let res = find_links(s).collect::<Vec<_>>();
        assert_eq!(
            res,
            vec![Link {
                start_index: 22,
                end_index: 58,
                link_type: LinkType::RustdocInclude(
                    PathBuf::from("fila a.rs"),
                    RangeOrAnchor::Range(LineRange::from(0..5)),
                    Default::default(),
                ),
                link_text: "{{#rustdoc_include \"fila a.rs\":1:5}}",
            }]
        );
    }

    #[test]
    fn test_find_links_playground_with_space_in_path() {
        let s = "Some random text with {{#playground \"fila a.rs\" editable no_run}}...";
        let res = find_links(s).collect::<Vec<_>>();
        assert_eq!(
            res,
            vec![Link {
                start_index: 22,
                end_index: 65,
                link_type: LinkType::Playground(
                    PathBuf::from("fila a.rs"),
                    vec!["editable", "no_run"],
                ),
                link_text: "{{#playground \"fila a.rs\" editable no_run}}",
            }]
        );
    }

    #[test]
    fn test_find_links_unclosed_quote() {
        let s = "Some random text with {{#include \"unclosed.md}}...";
        let res = find_links(s).collect::<Vec<_>>();
        assert_eq!(
            res,
            vec![Link {
                start_index: 22,
                end_index: 47,
                link_type: LinkType::Invalid("unclosed quote in path".to_string()),
                link_text: "{{#include \"unclosed.md}}",
            }]
        );
    }

    #[test]
    fn test_find_links_with_escaped_quotes_in_path() {
        let s = "Some random text with {{#include \"file \\\"name\\\".md\"}}...";
        let res = find_links(s).collect::<Vec<_>>();
        assert_eq!(
            res,
            vec![Link {
                start_index: 22,
                end_index: 53,
                link_type: LinkType::Include(
                    PathBuf::from("file \"name\".md"),
                    RangeOrAnchor::Range(LineRange::from(..)),
                    Default::default(),
                ),
                link_text: "{{#include \"file \\\"name\\\".md\"}}",
            }]
        );
    }

    #[test]
    fn test_find_links_with_anchor() {
        let s = "Some random text with {{#include file.rs:anchor}}...";
        let res = find_links(s).collect::<Vec<_>>();
        println!("\nOUTPUT: {res:?}\n");
        assert_eq!(
            res,
            vec![Link {
                start_index: 22,
                end_index: 49,
                link_type: LinkType::Include(
                    PathBuf::from("file.rs"),
                    RangeOrAnchor::Anchor(String::from("anchor")),
                    Default::default(),
                ),
                link_text: "{{#include file.rs:anchor}}",
            }]
        );
    }

    #[test]
    fn test_find_links_escaped_link() {
        let s = "Some random text with escaped playground \\{{#playground file.rs editable}} ...";

        let res = find_links(s).collect::<Vec<_>>();
        println!("\nOUTPUT: {res:?}\n");

        assert_eq!(
            res,
            vec![Link {
                start_index: 41,
                end_index: 74,
                link_type: LinkType::Escaped,
                link_text: "\\{{#playground file.rs editable}}",
            }]
        );
    }

    #[test]
    fn test_find_playgrounds_with_properties() {
        let s = "Some random text with escaped playground {{#playground file.rs editable }} and some \
                 more\n text {{#playground my.rs editable no_run should_panic}} ...";

        let res = find_links(s).collect::<Vec<_>>();
        println!("\nOUTPUT: {res:?}\n");
        assert_eq!(
            res,
            vec![
                Link {
                    start_index: 41,
                    end_index: 74,
                    link_type: LinkType::Playground(PathBuf::from("file.rs"), vec!["editable"]),
                    link_text: "{{#playground file.rs editable }}",
                },
                Link {
                    start_index: 95,
                    end_index: 145,
                    link_type: LinkType::Playground(
                        PathBuf::from("my.rs"),
                        vec!["editable", "no_run", "should_panic"],
                    ),
                    link_text: "{{#playground my.rs editable no_run should_panic}}",
                },
            ]
        );
    }

    #[test]
    fn test_find_all_link_types() {
        let s = "Some random text with escaped playground {{#include file.rs}} and \\{{#contents are \
                 insignifficant in escaped link}} some more\n text  {{#playground my.rs editable \
                 no_run should_panic}} ...";

        let res = find_links(s).collect::<Vec<_>>();
        println!("\nOUTPUT: {res:?}\n");
        assert_eq!(res.len(), 3);
        assert_eq!(
            res[0],
            Link {
                start_index: 41,
                end_index: 61,
                link_type: LinkType::Include(
                    PathBuf::from("file.rs"),
                    RangeOrAnchor::Range(LineRange::from(..)),
                    Default::default(),
                ),
                link_text: "{{#include file.rs}}",
            }
        );
        assert_eq!(
            res[1],
            Link {
                start_index: 66,
                end_index: 115,
                link_type: LinkType::Escaped,
                link_text: "\\{{#contents are insignifficant in escaped link}}",
            }
        );
        assert_eq!(
            res[2],
            Link {
                start_index: 133,
                end_index: 183,
                link_type: LinkType::Playground(
                    PathBuf::from("my.rs"),
                    vec!["editable", "no_run", "should_panic"]
                ),
                link_text: "{{#playground my.rs editable no_run should_panic}}",
            }
        );
    }

    #[test]
    fn parse_without_colon_includes_all() {
        let link_type = parse_include_path("arbitrary").unwrap();
        assert_eq!(
            link_type,
            LinkType::Include(
                PathBuf::from("arbitrary"),
                RangeOrAnchor::Range(LineRange::from(RangeFull)),
                Default::default(),
            )
        );
    }

    #[test]
    fn parse_without_colon_and_with_params_includes_all() {
        let link_type = parse_include_path("arbitrary strip_start:4").unwrap();
        assert_eq!(
            link_type,
            LinkType::Include(
                PathBuf::from("arbitrary"),
                RangeOrAnchor::Range(LineRange::from(RangeFull)),
                #[allow(
                    clippy::needless_update,
                    reason = "Avoid broken test when add new parameters"
                )]
                IncludeLinksParams {
                    strip_start: 4,
                    ..Default::default()
                },
            )
        );
    }

    #[test]
    fn parse_with_nothing_after_colon_includes_all() {
        let link_type = parse_include_path("arbitrary:").unwrap();
        assert_eq!(
            link_type,
            LinkType::Include(
                PathBuf::from("arbitrary"),
                RangeOrAnchor::Range(LineRange::from(RangeFull)),
                Default::default(),
            )
        );
    }

    #[test]
    fn parse_with_nothing_after_colon_and_param_includes_all() {
        let link_type = parse_include_path("arbitrary: strip_start:4").unwrap();
        assert_eq!(
            link_type,
            LinkType::Include(
                PathBuf::from("arbitrary"),
                RangeOrAnchor::Range(LineRange::from(RangeFull)),
                #[allow(
                    clippy::needless_update,
                    reason = "Avoid broken test when add new parameters"
                )]
                IncludeLinksParams {
                    strip_start: 4,
                    ..Default::default()
                },
            )
        );
    }

    #[test]
    fn parse_with_two_colons_includes_all() {
        let link_type = parse_include_path("arbitrary::").unwrap();
        assert_eq!(
            link_type,
            LinkType::Include(
                PathBuf::from("arbitrary"),
                RangeOrAnchor::Range(LineRange::from(RangeFull)),
                Default::default(),
            )
        );
    }

    #[test]
    fn parse_with_garbage_after_two_colons_includes_all() {
        let link_type = parse_include_path("arbitrary::NaN").unwrap();
        assert_eq!(
            link_type,
            LinkType::Include(
                PathBuf::from("arbitrary"),
                RangeOrAnchor::Range(LineRange::from(RangeFull)),
                Default::default(),
            )
        );
    }

    #[test]
    fn parse_with_one_number_after_colon_only_that_line() {
        let link_type = parse_include_path("arbitrary:5").unwrap();
        assert_eq!(
            link_type,
            LinkType::Include(
                PathBuf::from("arbitrary"),
                RangeOrAnchor::Range(LineRange::from(4..5)),
                Default::default(),
            )
        );
    }

    #[test]
    fn parse_with_one_based_start_becomes_zero_based() {
        let link_type = parse_include_path("arbitrary:1").unwrap();
        assert_eq!(
            link_type,
            LinkType::Include(
                PathBuf::from("arbitrary"),
                RangeOrAnchor::Range(LineRange::from(0..1)),
                Default::default(),
            )
        );
    }

    #[test]
    fn parse_with_zero_based_start_stays_zero_based_but_is_probably_an_error() {
        let link_type = parse_include_path("arbitrary:0").unwrap();
        assert_eq!(
            link_type,
            LinkType::Include(
                PathBuf::from("arbitrary"),
                RangeOrAnchor::Range(LineRange::from(0..1)),
                Default::default(),
            )
        );
    }

    #[test]
    fn parse_start_only_range() {
        let link_type = parse_include_path("arbitrary:5:").unwrap();
        assert_eq!(
            link_type,
            LinkType::Include(
                PathBuf::from("arbitrary"),
                RangeOrAnchor::Range(LineRange::from(4..)),
                Default::default(),
            )
        );
    }

    #[test]
    fn parse_start_only_range_and_params() {
        let link_type = parse_include_path("arbitrary:5: strip_start:4").unwrap();
        assert_eq!(
            link_type,
            LinkType::Include(
                PathBuf::from("arbitrary"),
                RangeOrAnchor::Range(LineRange::from(4..)),
                #[allow(
                    clippy::needless_update,
                    reason = "Avoid broken test when add new parameters"
                )]
                IncludeLinksParams {
                    strip_start: 4,
                    ..Default::default()
                },
            )
        );
    }

    #[test]
    fn parse_start_with_garbage_interpreted_as_start_only_range() {
        let link_type = parse_include_path("arbitrary:5:NaN").unwrap();
        assert_eq!(
            link_type,
            LinkType::Include(
                PathBuf::from("arbitrary"),
                RangeOrAnchor::Range(LineRange::from(4..)),
                Default::default(),
            )
        );
    }

    #[test]
    fn parse_end_only_range() {
        let link_type = parse_include_path("arbitrary::5").unwrap();
        assert_eq!(
            link_type,
            LinkType::Include(
                PathBuf::from("arbitrary"),
                RangeOrAnchor::Range(LineRange::from(..5)),
                Default::default(),
            )
        );
    }

    #[test]
    fn parse_end_only_range_and_param() {
        let link_type = parse_include_path("arbitrary::5 strip_start:4").unwrap();
        assert_eq!(
            link_type,
            LinkType::Include(
                PathBuf::from("arbitrary"),
                RangeOrAnchor::Range(LineRange::from(..5)),
                #[allow(
                    clippy::needless_update,
                    reason = "Avoid broken test when add new parameters"
                )]
                IncludeLinksParams {
                    strip_start: 4,
                    ..Default::default()
                },
            )
        );
    }

    #[test]
    fn parse_start_and_end_range() {
        let link_type = parse_include_path("arbitrary:5:10").unwrap();
        assert_eq!(
            link_type,
            LinkType::Include(
                PathBuf::from("arbitrary"),
                RangeOrAnchor::Range(LineRange::from(4..10)),
                Default::default(),
            )
        );
    }

    #[test]
    fn parse_with_negative_interpreted_as_anchor() {
        let link_type = parse_include_path("arbitrary:-5").unwrap();
        assert_eq!(
            link_type,
            LinkType::Include(
                PathBuf::from("arbitrary"),
                RangeOrAnchor::Anchor("-5".to_string()),
                Default::default(),
            )
        );
    }

    #[test]
    fn parse_with_floating_point_interpreted_as_anchor() {
        let link_type = parse_include_path("arbitrary:-5.7").unwrap();
        assert_eq!(
            link_type,
            LinkType::Include(
                PathBuf::from("arbitrary"),
                RangeOrAnchor::Anchor("-5.7".to_string()),
                Default::default(),
            )
        );
    }

    #[test]
    fn parse_with_anchor_followed_by_colon() {
        let link_type = parse_include_path("arbitrary:some-anchor:this-gets-ignored").unwrap();
        assert_eq!(
            link_type,
            LinkType::Include(
                PathBuf::from("arbitrary"),
                RangeOrAnchor::Anchor("some-anchor".to_string()),
                Default::default(),
            )
        );
    }

    #[test]
    fn parse_with_more_than_three_colons_ignores_everything_after_third_colon() {
        let link_type = parse_include_path("arbitrary:5:10:17:anything:").unwrap();
        assert_eq!(
            link_type,
            LinkType::Include(
                PathBuf::from("arbitrary"),
                RangeOrAnchor::Range(LineRange::from(4..10)),
                Default::default(),
            )
        );
    }

    #[test]
    fn parse_quoted_path_without_colon_includes_all() {
        let link_type = parse_include_path(r#""arbitrary file name.md""#).unwrap();
        assert_eq!(
            link_type,
            LinkType::Include(
                PathBuf::from("arbitrary file name.md"),
                RangeOrAnchor::Range(LineRange::from(RangeFull)),
                Default::default(),
            )
        );
    }

    #[test]
    fn parse_quoted_path_with_range() {
        let link_type = parse_include_path(r#""arbitrary file name.md":5:10"#).unwrap();
        assert_eq!(
            link_type,
            LinkType::Include(
                PathBuf::from("arbitrary file name.md"),
                RangeOrAnchor::Range(LineRange::from(4..10)),
                Default::default(),
            )
        );
    }

    #[test]
    fn parse_quoted_path_with_range_and_params() {
        let link_type =
            parse_include_path(r#""arbitrary file name.md":5:10 strip_start:4"#).unwrap();
        assert_eq!(
            link_type,
            LinkType::Include(
                PathBuf::from("arbitrary file name.md"),
                RangeOrAnchor::Range(LineRange::from(4..10)),
                #[allow(
                    clippy::needless_update,
                    reason = "Avoid broken test when add new parameters"
                )]
                IncludeLinksParams {
                    strip_start: 4,
                    ..Default::default()
                },
            )
        );
    }

    #[test]
    fn parse_quoted_path_with_anchor() {
        let link_type = parse_include_path(r#""arbitrary file name.md":some-anchor"#).unwrap();
        assert_eq!(
            link_type,
            LinkType::Include(
                PathBuf::from("arbitrary file name.md"),
                RangeOrAnchor::Anchor("some-anchor".to_string()),
                Default::default(),
            )
        );
    }

    #[test]
    fn parse_quoted_path_with_escapes() {
        let link_type = parse_include_path(r#""file \"name\".md""#).unwrap();
        assert_eq!(
            link_type,
            LinkType::Include(
                PathBuf::from("file \"name\".md"),
                RangeOrAnchor::Range(LineRange::from(RangeFull)),
                Default::default(),
            )
        );
    }

    #[test]
    fn parse_quoted_path_preserves_whitespace() {
        let link_type = parse_include_path(r#""  spaces   ""#).unwrap();
        assert_eq!(
            link_type,
            LinkType::Include(
                PathBuf::from("  spaces   "),
                RangeOrAnchor::Range(LineRange::from(RangeFull)),
                Default::default(),
            )
        );
    }

    #[test]
    fn parse_quoted_path_unclosed_returns_error() {
        assert_eq!(
            parse_include_path(r#""unclosed.md"#),
            Some(LinkType::Invalid("unclosed quote in path".to_string()))
        );
        assert_eq!(
            parse_rustdoc_include_path(r#""unclosed.rs"#),
            Some(LinkType::Invalid("unclosed quote in path".to_string()))
        );
        assert_eq!(
            parse_playground_args(r#""unclosed.rs"#),
            Some(LinkType::Invalid("unclosed quote in path".to_string()))
        );
        for input in [
            r#""unclosed\"escaped.rs"#,
            r#""unclosed trailing backslash\"#,
        ] {
            assert_eq!(
                parse_include_path(input),
                Some(LinkType::Invalid("unclosed quote in path".to_string())),
                "input: {input:?}"
            );
            assert_eq!(
                parse_rustdoc_include_path(input),
                Some(LinkType::Invalid("unclosed quote in path".to_string())),
                "input: {input:?}"
            );
            assert_eq!(
                parse_playground_args(input),
                Some(LinkType::Invalid("unclosed quote in path".to_string())),
                "input: {input:?}"
            );
        }
    }

    #[test]
    fn test_replace_all_unclosed_quote() {
        let start = "Some text with {{#include \"unclosed.md}} here.";
        let mut chapter_title = "test".to_owned();
        let err = replace_all(start, "", "", 0, &mut chapter_title, false).unwrap_err();
        assert_eq!(err.content, start);
    }

    #[test]
    fn include_and_rustdoc_include_parse_quoted_paths_identically() {
        for input in [
            r#""my file.md""#,
            r#""my file.md":5:10"#,
            r#""my file.md":my-anchor"#,
        ] {
            let inc = parse_include_path(input).unwrap();
            let rust = parse_rustdoc_include_path(input).unwrap();
            match (&inc, &rust) {
                (LinkType::Include(p1, r1, _), LinkType::RustdocInclude(p2, r2, _)) => {
                    assert_eq!(p1, p2, "path mismatch for {input:?}");
                    assert_eq!(r1, r2, "range/anchor mismatch for {input:?}");
                }
                _ => panic!("expected Include and RustdocInclude, got {inc:?} vs {rust:?}"),
            }
        }
    }

    #[test]
    fn playground_quoted_path_with_props() {
        let result = parse_playground_args(r#""my file.rs" prop1 prop2"#).unwrap();
        match result {
            LinkType::Playground(path, props) => {
                assert_eq!(path, PathBuf::from("my file.rs"));
                assert_eq!(props, vec!["prop1", "prop2"]);
            }
            _ => panic!("expected Playground, got {result:?}"),
        }
    }

    #[test]
    fn playground_quoted_path_with_escaped_quote() {
        let result = parse_playground_args(r#""file \"name\".rs" editable"#).unwrap();
        match result {
            LinkType::Playground(path, props) => {
                assert_eq!(path, PathBuf::from(r#"file "name".rs"#));
                assert_eq!(props, vec!["editable"]);
            }
            _ => panic!("expected Playground, got {result:?}"),
        }
    }

    #[test]
    fn unquoted_paths_parse_as_before() {
        assert_eq!(
            parse_include_path("plain.md:1:5").unwrap(),
            LinkType::Include(
                PathBuf::from("plain.md"),
                RangeOrAnchor::Range(LineRange::from(0..5)),
                Default::default()
            )
        );
        assert_eq!(
            parse_rustdoc_include_path("plain.rs:1:5").unwrap(),
            LinkType::RustdocInclude(
                PathBuf::from("plain.rs"),
                RangeOrAnchor::Range(LineRange::from(0..5)),
                Default::default()
            )
        );
        match parse_playground_args("plain.rs editable no_run").unwrap() {
            LinkType::Playground(path, props) => {
                assert_eq!(path, PathBuf::from("plain.rs"));
                assert_eq!(props, vec!["editable", "no_run"]);
            }
            other => panic!("expected Playground, got {other:?}"),
        }
        assert_eq!(parse_include_path(""), None);
        assert_eq!(parse_rustdoc_include_path(""), None);
        assert_eq!(parse_playground_args(""), None);
        assert_eq!(parse_include_path("   "), None);
        assert_eq!(parse_rustdoc_include_path("   "), None);
        assert_eq!(parse_playground_args("   "), None);
    }

    #[test]
    fn quoted_path_escapes() {
        // Only `\"` and `\\` are escape sequences; any other `\X` keeps the
        // backslash, so paths like `C:\Users\file.md` keep working.
        let cases = [
            (r#"folder\\file.md""#, r"folder\file.md"),
            (r#"path\to\target.md""#, r"path\to\target.md"),
            (r#"dir\new\file.md""#, r"dir\new\file.md"),
            (r#"C:\Users\test\file.md""#, r"C:\Users\test\file.md"),
            (
                r#"C:/Users/name\docs/file.md""#,
                r"C:/Users/name\docs/file.md",
            ),
            (r#".\docs\my file.md""#, r".\docs\my file.md"),
            (r#"папка\файл.md""#, r"папка\файл.md"),
            (r#"\α\β.md""#, r"\α\β.md"),
            (r#"\🦀\test.md""#, r"\🦀\test.md"),
            (r#"\a\b\c\d.md""#, r"\a\b\c\d.md"),
            (r#"file \"name\".md""#, r#"file "name".md"#),
            (r#"my\"quoted\file.md""#, r#"my"quoted\file.md"#),
            (r#"a\\b\tc\nd\\e\"f""#, r#"a\b\tc\nd\e"f"#),
            (r#"C:\\Users\\file.md""#, r"C:\Users\file.md"),
            (
                r#"/usr/local/my docs/file.md""#,
                "/usr/local/my docs/file.md",
            ),
            (r#"file:with:colons.md""#, "file:with:colons.md"),
            (r#"""#, ""),
        ];
        for (input, expected) in cases {
            let (path, _) = parse_quoted_path(input)
                .unwrap_or_else(|e| panic!("failed to parse {input:?}: {e}"));
            assert_eq!(path, PathBuf::from(expected), "input: {input:?}");
        }
    }

    #[test]
    fn quoted_path_rest_after_closing_quote() {
        let (path, rest) = parse_quoted_path(r#"path\\file.md":5:10"#).unwrap();
        assert_eq!(path, PathBuf::from(r"path\file.md"));
        assert_eq!(rest, ":5:10");

        let (path, rest) = parse_quoted_path(r#"a\"b\\c.md":2:4"#).unwrap();
        assert_eq!(path, PathBuf::from(r#"a"b\c.md"#));
        assert_eq!(rest, ":2:4");

        let (path, rest) = parse_quoted_path(r#"my docs\file.md":10:20"#).unwrap();
        assert_eq!(path, PathBuf::from(r"my docs\file.md"));
        assert_eq!(rest, ":10:20");

        // Doubled backslash right before the closing quote: `\\` -> `\`, then close.
        let (path, rest) = parse_quoted_path(r#"path\\":5"#).unwrap();
        assert_eq!(path, PathBuf::from(r"path\"));
        assert_eq!(rest, ":5");
    }
}

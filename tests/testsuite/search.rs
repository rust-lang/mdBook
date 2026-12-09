//! Tests for search support.

use crate::prelude::*;
use mdbook_core::book::{BookItem, Chapter};
use snapbox::file;
use std::path::Path;

fn read_book_index(root: &Path) -> serde_json::Value {
    let index_path = glob_one(root, "book/searchindex*.js");
    let index = read_to_string(&index_path);
    let index =
        index.trim_start_matches("window.search = Object.assign(window.search, JSON.parse('");
    let index = index.trim_end_matches("'));");
    // We need unescape the string as it's supposed to be an escaped JS string.
    serde_json::from_str(&index.replace("\\'", "'").replace("\\\\", "\\")).unwrap()
}

// Some spot checks for the generation of the search index.
#[test]
fn reasonable_search_index() {
    let mut test = BookTest::from_dir("search/reasonable_search_index");
    test.build();
    let index = read_book_index(&test.dir);

    let doc_urls = index["doc_urls"].as_array().unwrap();
    eprintln!("doc_urls={doc_urls:#?}",);
    let get_doc_ref = |url: &str| -> String {
        doc_urls
            .iter()
            .position(|s| s == url)
            .unwrap_or_else(|| panic!("failed to find {url}"))
            .to_string()
    };

    let first_chapter = get_doc_ref("first/index.html#first-chapter");
    let introduction = get_doc_ref("intro.html#introduction");
    let some_section = get_doc_ref("first/index.html#some-section");
    let includes = get_doc_ref("first/includes.html#includes");
    let summary = get_doc_ref("first/includes.html#summary");
    let no_headers = get_doc_ref("first/no-headers.html");
    let duplicate_headers = get_doc_ref("first/duplicate-headers.html#duplicate-headers");
    let duplicate_headers_1 = get_doc_ref("first/duplicate-headers.html#header-text-1");
    let heading_attrs_top = get_doc_ref("first/heading-attributes.html#attrs");
    let heading_attrs = get_doc_ref("first/heading-attributes.html#both");
    let sneaky = get_doc_ref("intro.html#sneaky");

    let bodyidx = &index["index"]["index"]["body"]["root"];
    let textidx = &bodyidx["t"]["e"]["x"]["t"];
    assert_eq!(textidx["df"], 2);
    assert_eq!(textidx["docs"][&first_chapter]["tf"], 1.0);
    assert_eq!(textidx["docs"][&introduction]["tf"], 1.0);

    let docs = &index["index"]["documentStore"]["docs"];
    assert_eq!(docs[&introduction]["breadcrumbs"], "Introduction");
    assert_eq!(docs[&sneaky]["breadcrumbs"], "Introduction » Sneaky");
    assert_eq!(docs[&first_chapter]["breadcrumbs"], "First Chapter");
    assert_eq!(docs[&first_chapter]["body"], "more text.");
    assert_eq!(
        docs[&some_section]["breadcrumbs"],
        "First Chapter » Some Section"
    );
    assert_eq!(docs[&some_section]["body"], "");
    assert_eq!(docs[&includes]["breadcrumbs"], "First Chapter » Includes");
    assert_eq!(
        docs[&summary]["body"],
        "Introduction First Chapter Includes Unicode No Headers Duplicate Headers Heading Attributes"
    );
    assert_eq!(
        docs[&summary]["breadcrumbs"],
        "First Chapter » Includes » Summary"
    );
    // See note about InlineHtml in search.rs. Ideally the `alert()` part
    // should not be in the index, but we don't have a way to scrub inline
    // html.
    assert_eq!(
        docs[&sneaky]["body"],
        "I put <HTML> in here! Sneaky inline event . But regular inline is indexed."
    );
    assert_eq!(
        docs[&no_headers]["breadcrumbs"],
        "First Chapter » No Headers"
    );
    assert_eq!(
        docs[&duplicate_headers]["breadcrumbs"],
        "First Chapter » Duplicate Headers"
    );
    assert_eq!(
        docs[&duplicate_headers_1]["breadcrumbs"],
        "First Chapter » Duplicate Headers » Header Text"
    );
    assert_eq!(
        docs[&no_headers]["body"],
        "Capybara capybara capybara. Capybara capybara capybara. ThisLongWordIsIncludedSoWeCanCheckThatSufficientlyLongWordsAreOmittedFromTheSearchIndex."
    );
    assert_eq!(
        docs[&heading_attrs_top]["breadcrumbs"],
        "First Chapter » Heading Attributes"
    );
    assert_eq!(
        docs[&heading_attrs]["breadcrumbs"],
        "First Chapter » Heading Attributes » Heading with id and classes"
    );
}

// This test is here to catch any unexpected changes to the search index.
#[test]
fn search_index_hasnt_changed_accidentally() {
    BookTest::from_dir("search/reasonable_search_index").check_file(
        "book/searchindex*.js",
        file!["search/reasonable_search_index/expected_index.js"],
    );
}

// Ability to disable search chapters.
#[test]
fn can_disable_individual_chapters() {
    let mut test = BookTest::from_dir("search/disable_search_chapter");
    test.build();
    let index = read_book_index(&test.dir);
    let doc_urls = index["doc_urls"].as_array().unwrap();
    let contains = |path| {
        doc_urls
            .iter()
            .any(|p| p.as_str().unwrap().starts_with(path))
    };
    assert!(contains("second.html"));
    assert!(!contains("second/"));
    assert!(!contains("first/disable_me.html"));
    assert!(contains("first/keep_me.html"));
}

// Test for a regression where search would fail if source_path is None.
// https://github.com/rust-lang/mdBook/pull/2550
#[test]
fn with_no_source_path() {
    let test = BookTest::from_dir("search/reasonable_search_index");
    let mut book = test.load_book();
    let chapter = Chapter::new("Sample chapter", String::new(), "sample.html", vec![]);
    book.book.items.push(BookItem::Chapter(chapter));
    book.build().unwrap();
}

// Checks that invalid settings in search chapter is rejected.
#[test]
fn chapter_settings_validation_error() {
    BookTest::from_dir("search/chapter_settings_validation_error").run("build", |cmd| {
        cmd.expect_failure().expect_stderr(str![[r#"
 INFO Book building has started
 INFO Running the html backend
ERROR Rendering failed
[TAB]Caused by: [output.html.search.chapter] key `does-not-exist` does not match any chapter paths

"#]]);
    });
}

// Checks that search breadcrumbs do not duplicate the chapter name when a
// heading in the chapter matches the chapter title.
// https://github.com/rust-lang/mdBook/issues/2265
#[test]
fn breadcrumbs_dedup_chapter_name() {
    let mut test = BookTest::init(|_| {});
    test.change_file(
        "src/SUMMARY.md",
        "\
# Summary

- [Introduction](intro.md)
- [Part1](part1.md)
  - [Chapter1](chapter1.md)
    - [Section1](section1.md)
  - [Intro](diff.md)
  - [Foo  bar](ws.md)
  - [Café](unicode.md)
",
    )
    .change_file(
        "src/intro.md",
        "# Introduction\n\nIntro body.\n\n## Subsection\n\nSub body.\n\n# Another\n\nOther body.\n",
    )
    .change_file("src/part1.md", "# Part1\n")
    .change_file("src/chapter1.md", "# Chapter1\n")
    .change_file(
        "src/section1.md",
        "# Section1\n\nBody.\n\n## Sub1\n\nBody.\n\n### Sub2\n\nBody.\n\n## Section1\n\nRepeated.\n\n## After\n\nBody.\n",
    )
    .change_file(
        "src/diff.md",
        "# Welcome\n\nBody.\n\n## Details\n\nMore.\n",
    )
    .change_file(
        "src/ws.md",
        "#   Foo   bar  \n\nBody.\n\n## Foo `bar`\n\nInline code.\n\n## Foo *bar*\n\nEmphasis.\n\n## Foo Bar\n\nCase differs.\n",
    )
    .change_file("src/unicode.md", "# café\n\nUnicode case.\n")
    .build();

    let index = read_book_index(&test.dir);
    let doc_urls = index["doc_urls"].as_array().unwrap();
    let docs = &index["index"]["documentStore"]["docs"];
    let breadcrumbs_for = |url: &str| -> &str {
        let doc_ref = doc_urls
            .iter()
            .position(|s| s == url)
            .unwrap_or_else(|| panic!("failed to find {url} in {doc_urls:?}"))
            .to_string();
        docs[&doc_ref]["breadcrumbs"].as_str().unwrap()
    };

    assert_eq!(breadcrumbs_for("intro.html#introduction"), "Introduction");
    assert_eq!(
        breadcrumbs_for("intro.html#subsection"),
        "Introduction » Subsection"
    );
    assert_eq!(
        breadcrumbs_for("intro.html#another"),
        "Introduction » Another"
    );

    assert_eq!(
        breadcrumbs_for("section1.html#section1"),
        "Part1 » Chapter1 » Section1"
    );
    assert_eq!(
        breadcrumbs_for("section1.html#sub1"),
        "Part1 » Chapter1 » Section1 » Sub1"
    );
    assert_eq!(
        breadcrumbs_for("section1.html#sub2"),
        "Part1 » Chapter1 » Section1 » Sub2"
    );
    assert_eq!(
        breadcrumbs_for("section1.html#section1-1"),
        "Part1 » Chapter1 » Section1"
    );
    assert_eq!(
        breadcrumbs_for("section1.html#after"),
        "Part1 » Chapter1 » Section1 » After"
    );

    assert_eq!(
        breadcrumbs_for("diff.html#welcome"),
        "Part1 » Intro » Welcome"
    );
    assert_eq!(
        breadcrumbs_for("diff.html#details"),
        "Part1 » Intro » Details"
    );

    assert_eq!(breadcrumbs_for("ws.html#foo---bar"), "Part1 » Foo bar");
    assert_eq!(breadcrumbs_for("ws.html#foo-bar"), "Part1 » Foo bar");
    assert_eq!(breadcrumbs_for("ws.html#foo-bar-1"), "Part1 » Foo bar");
    assert_eq!(breadcrumbs_for("ws.html#foo-bar-2"), "Part1 » Foo bar");
    assert_eq!(breadcrumbs_for("unicode.html#café"), "Part1 » Café");
}

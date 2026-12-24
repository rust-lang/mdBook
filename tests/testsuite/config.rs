//! Tests for book configuration loading.

use mdbook_core::utils::fs::write;
use mdbook_driver::MDBook;

use crate::prelude::*;

// Test that config can load from environment variable.
#[test]
fn config_from_env() {
    BookTest::from_dir("config/empty")
        .run("build", |cmd| {
            cmd.env("MDBOOK_BOOK__TITLE", "Custom env title");
        })
        .check_file_contains(
            "book/index.html",
            "<title>Chapter 1 - Custom env title</title>",
        );

    // json for some subtable
    //
}

// Test environment config with JSON.
#[test]
fn config_json_from_env() {
    // build table
    BookTest::from_dir("config/empty")
        .run("build", |cmd| {
            cmd.env(
                "MDBOOK_BOOK",
                r#"{"title": "My Awesome Book", "authors": ["Michael-F-Bryan"]}"#,
            );
        })
        .check_file_contains(
            "book/index.html",
            "<title>Chapter 1 - My Awesome Book</title>",
        );

    // book table
    BookTest::from_dir("config/empty")
        .run("build", |cmd| {
            cmd.env("MDBOOK_BUILD", r#"{"build-dir": "alt"}"#);
        })
        .check_file_contains("alt/index.html", "<title>Chapter 1</title>");
}

// Test that a preprocessor receives config set in the environment.
#[test]
fn preprocessor_cfg_from_env() {
    let mut test = BookTest::from_dir("config/empty");
    test.rust_program(
        "cat-to-file",
        r#"
        fn main() {
            use std::io::Read;
            let mut s = String::new();
            std::io::stdin().read_to_string(&mut s).unwrap();
            std::fs::write("out.txt", s).unwrap();
            println!("{{\"items\": []}}");
        }
        "#,
    )
    .run("build", |cmd| {
        cmd.env(
            "MDBOOK_PREPROCESSOR__CAT_TO_FILE",
            r#"{"command":"./cat-to-file", "array": [1,2,3], "number": 123}"#,
        );
    });
    let out = read_to_string(test.dir.join("out.txt"));
    let (ctx, _book) = mdbook_preprocessor::parse_input(out.as_bytes()).unwrap();
    let cfg: serde_json::Value = ctx.config.get("preprocessor.cat-to-file").unwrap().unwrap();
    assert_eq!(
        cfg,
        serde_json::json!({
            "command": "./cat-to-file",
            "array": [1,2,3],
            "number": 123,
        })
    );
}

// Test that a renderer receives config set in the environment.
#[test]
fn output_cfg_from_env() {
    let mut test = BookTest::from_dir("config/empty");
    test.rust_program(
        "cat-to-file",
        r#"
        fn main() {
            use std::io::Read;
            let mut s = String::new();
            std::io::stdin().read_to_string(&mut s).unwrap();
            std::fs::write("out.txt", s).unwrap();
        }
        "#,
    )
    .run("build", |cmd| {
        cmd.env(
            "MDBOOK_OUTPUT__CAT_TO_FILE",
            r#"{"command":"./cat-to-file", "array": [1,2,3], "number": 123}"#,
        );
    });
    let out = read_to_string(test.dir.join("book/out.txt"));
    let ctx = mdbook_renderer::RenderContext::from_json(out.as_bytes()).unwrap();
    let cfg: serde_json::Value = ctx.config.get("output.cat-to-file").unwrap().unwrap();
    assert_eq!(
        cfg,
        serde_json::json!({
            "command": "./cat-to-file",
            "array": [1,2,3],
            "number": 123,
        })
    );
}

// An invalid key at the top level.
#[test]
fn bad_config_top_level() {
    BookTest::init(|_| {})
        .change_file("book.toml", "foo = 123")
        .run("build", |cmd| {
            cmd.expect_failure()
                .expect_stdout(str![[""]])
                .expect_stderr(str![[r#"
ERROR Invalid configuration file
[TAB]Caused by: TOML parse error at line 1, column 1
  |
1 | foo = 123
  | ^^^
unknown field `foo`, expected one of `book`, `build`, `rust`, `output`, `preprocessor`


"#]]);
        });
}

// An invalid table at the top level.
#[test]
fn bad_config_top_level_table() {
    BookTest::init(|_| {})
        .change_file(
            "book.toml",
            "[other]\n\
            foo = 123",
        )
        .run("build", |cmd| {
            cmd.expect_failure()
                .expect_stdout(str![[""]])
                .expect_stderr(str![[r#"
ERROR Invalid configuration file
[TAB]Caused by: TOML parse error at line 1, column 2
  |
1 | [other]
  |  ^^^^^
unknown field `other`, expected one of `book`, `build`, `rust`, `output`, `preprocessor`


"#]]);
        });
}

// An invalid key in the main book table.
#[test]
fn bad_config_in_book_table() {
    BookTest::init(|_| {})
        .change_file(
            "book.toml",
            "[book]\n\
             title = \"bad-config\"\n\
             foo = 123"
        )
        .run("build", |cmd| {
            cmd.expect_failure()
                .expect_stdout(str![[""]])
                .expect_stderr(str![[r#"
ERROR Invalid configuration file
[TAB]Caused by: TOML parse error at line 3, column 1
  |
3 | foo = 123
  | ^^^
unknown field `foo`, expected one of `title`, `authors`, `description`, `src`, `language`, `text-direction`, `logo`


"#]]);
        });
}

// An invalid key in the main rust table.
#[test]
fn bad_config_in_rust_table() {
    BookTest::init(|_| {})
        .change_file(
            "book.toml",
            "[rust]\n\
             title = \"bad-config\"\n",
        )
        .run("build", |cmd| {
            cmd.expect_failure()
                .expect_stdout(str![[""]])
                .expect_stderr(str![[r#"
ERROR Invalid configuration file
[TAB]Caused by: TOML parse error at line 2, column 1
  |
2 | title = "bad-config"
  | ^^^^^
unknown field `title`, expected `edition`


"#]]);
        });
}

// An invalid key in the output.html table.
#[test]
fn bad_config_in_html_table() {
    BookTest::init(|_| {})
        .change_file(
            "book.toml",
            "[book]\n\
             title = \"bad-config\"\n\
             \n\
             [output.html]\n\
             foo = 123\n",
        )
        .run("build", |cmd| {
            cmd.expect_failure()
                .expect_stdout(str![[""]])
                .expect_stderr(str![[r#"
 INFO Book building has started
 INFO Running the html backend
ERROR Rendering failed
[TAB]Caused by: Failed to deserialize `output.html`
[TAB]Caused by: unknown field `foo`, expected one of [..]


"#]]);
        });
}

// An invalid top-level key in the environment.
#[test]
fn env_invalid_config_key() {
    BookTest::from_dir("config/empty").run("build", |cmd| {
        cmd.env("MDBOOK_FOO", "testing")
            .expect_stdout(str![[""]])
            .expect_stderr(str![[r#"
 INFO Book building has started
 INFO Running the html backend
 INFO HTML book written to `[ROOT]/book`

"#]]);
    });
}

// An invalid value in the environment.
#[test]
fn env_invalid_value() {
    BookTest::from_dir("config/empty")
        .run("build", |cmd| {
            cmd.env("MDBOOK_BOOK", r#"{"titlez": "typo"}"#)
                .expect_failure()
                .expect_stdout(str![[""]])
                .expect_stderr(str![[r#"
ERROR unknown field `titlez`, expected one of `title`, `authors`, `description`, `src`, `language`, `text-direction`, `logo`


"#]]);
        })
        .run("build", |cmd| {
            cmd.env("MDBOOK_BOOK__TITLE", r#"{"looks like obj": "abc"}"#)
                .expect_failure()
                .expect_stdout(str![[""]])
                .expect_stderr(str![[r#"
ERROR invalid type: map, expected a string
in `title`


"#]]);
        })
        // This is not valid JSON, so falls back to be interpreted as a string.
        .run("build", |cmd| {
            cmd.env("MDBOOK_BOOK__TITLE", r#"{braces}"#)
                .expect_stdout(str![[""]])
                .expect_stderr(str![[r#"
 INFO Book building has started
 INFO Running the html backend
 INFO HTML book written to `[ROOT]/book`

"#]]);
        })
        .check_file_contains("book/index.html", "<title>Chapter 1 - {braces}</title>");
}

// Replacing the entire book table from the environment.
#[test]
fn env_entire_book_table() {
    BookTest::init(|_| {})
        .change_file(
            "book.toml",
            "[book]\n\
             title = \"config title\"\n\
            ",
        )
        .run("build", |cmd| {
            cmd.env("MDBOOK_BOOK", r#"{"description": "custom description"}"#);
        })
        // The book.toml title is removed.
        .check_file_contains("book/index.html", "<title>Chapter 1</title>")
        .check_file_contains(
            "book/index.html",
            r#"<meta name="description" property="og:description" content="custom description">"#,
        );
}

// Replacing the entire output or preprocessor table from the environment.
#[test]
fn env_entire_output_preprocessor_table() {
    BookTest::from_dir("config/empty")
        .rust_program(
            "mdbook-my-preprocessor",
            r#"
            fn main() {
                let mut args = std::env::args().skip(1);
                if args.next().as_deref() == Some("supports") {
                    return;
                }
                use std::io::Read;
                let mut s = String::new();
                std::io::stdin().read_to_string(&mut s).unwrap();
                assert!(s.contains("custom preprocessor config"));
                println!("{{\"items\": []}}");
            }
            "#,
        )
        .rust_program(
            "mdbook-my-output",
            r#"
            fn main() {
                use std::io::Read;
                let mut s = String::new();
                std::io::stdin().read_to_string(&mut s).unwrap();
                assert!(s.contains("custom output config"));
                eprintln!("preprocessor saw custom config");
            }
            "#,
        )
        .run("build", |cmd| {
            let mut paths: Vec<_> =
                std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()).collect();
            paths.push(cmd.dir.clone());
            let path = std::env::join_paths(paths).unwrap().into_string().unwrap();

            cmd.env(
                "MDBOOK_OUTPUT",
                r#"{"my-output": {"foo": "custom output config"}}"#,
            )
            .env(
                "MDBOOK_PREPROCESSOR",
                r#"{"my-preprocessor": {"foo": "custom preprocessor config"}}"#,
            )
            .env("PATH", path)
            .expect_stdout(str![[""]])
            .expect_stderr(str![[r#"
 INFO Book building has started
 INFO Running the my-output backend
 INFO Invoking the "my-output" renderer
preprocessor saw custom config

"#]]);
        })
        // No HTML output
        .check_file_list("book", str![[""]]);
}

// Check that the `zoomable-images` setting is working as expected.
#[test]
fn zoomable_images() {
    const ZOOMABLE_IMG_MARKER: &str = "<input class=\"checkbox-img\" type=\"checkbox\">";
    // By default, `zoomable-images` is enabled, so the zoomable images feature "marker"
    // (the extra HTML generated for the feature to work) should be present in the generated book.
    BookTest::from_dir("config/empty")
        .run("build", |_cmd| {})
        .check_file_contains("book/index.html", ZOOMABLE_IMG_MARKER);
    // Now we disable it, so the marker shouldn't be present in the generated book anymore.
    BookTest::from_dir("config/empty")
        .change_file("book.toml", "[output.html]\nzoomable-images = false")
        .run("build", |_cmd| {})
        .check_file_doesnt_contain("book/index.html", ZOOMABLE_IMG_MARKER);
}

#[test]
fn load_with_book_toml_implicit() {
    let mut bt = BookTest::from_dir("config/empty");
    let book_toml = r#"
[book]
title = "implicit"
    "#;
    write(&bt.dir.join("book.toml"), book_toml.as_bytes()).unwrap();
    assert!(bt.dir.join("book.toml").exists());

    bt.build()
        .check_file_contains("book/index.html", "<title>Chapter 1 - implicit</title>");
}

#[test]
fn load_with_book_toml_explicit() {
    let mut bt = BookTest::from_dir("config/empty");
    let bt_dir = bt.dir.clone();
    let book_toml = r#"
[book]
title = "explicit"
    "#;
    write(&bt.dir.join("book.toml"), book_toml.as_bytes()).unwrap();
    assert!(bt.dir.join("book.toml").exists());

    let md = MDBook::load_with_config_file(&bt_dir, &bt_dir.join("book.toml")).unwrap();
    md.build().unwrap();

    bt.check_file_contains("book/index.html", "<title>Chapter 1 - explicit</title>");
}

#[test]
fn load_with_alternate_toml() {
    let mut bt = BookTest::from_dir("config/custom");
    let bt_dir = bt.dir.clone();
    bt.build(); // necessary, otherwise, next `check_file_contains` will build and overwrite what `load_with_config_file` did.

    assert!(!bt_dir.join("book.toml").exists());
    assert!(bt_dir.join("config.toml").exists());

    MDBook::load_with_config_file(&bt_dir, &bt_dir.join("config.toml"))
        .unwrap()
        .build()
        .unwrap();

    bt.check_file_contains("book/index.html", "<title>Chapter 1 - custom</title>");
}

#[test]
fn load_with_alternate_toml_with_book_toml_present() {
    let mut bt = BookTest::from_dir("config/custom");
    let bt_dir = bt.dir.clone();
    bt.build();

    let book_toml = r#"
[book]
title = "alternate"
    "#;

    write(&bt.dir.join("book.toml"), book_toml.as_bytes()).unwrap();

    MDBook::load_with_config_file(&bt_dir, &bt_dir.join("config.toml"))
        .unwrap()
        .build()
        .unwrap();

    bt.check_file_contains("book/index.html", "<title>Chapter 1 - custom</title>");
}

#[test]
fn load_with_config_default() {
    BookTest::from_dir("config/custom")
        .build()
        .check_file_contains("book/index.html", "<title>Chapter 1</title>");
}

#[test]
fn load_with_missing_file() {
    let bt = BookTest::from_dir("config/empty");
    let bt_dir = bt.dir.clone();
    assert!(MDBook::load_with_config_file(&bt_dir, &bt_dir.join("not-there.toml")).is_err());
}

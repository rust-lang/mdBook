//! Tests for include preprocessor.

use crate::prelude::*;
use snapbox::file;

// Basic test for #include.
#[test]
fn include() {
    BookTest::from_dir("includes/all_includes")
        .check_main_file(
            "book/includes.html",
            str![[r##"
<h1 id="basic-includes"><a class="header" href="#basic-includes">Basic Includes</a></h1>
<h2 id="sample"><a class="header" href="#sample">Sample</a></h2>
<p>This is a sample include.</p>
<h2 id="file-with-space-in-name"><a class="header" href="#file-with-space-in-name">File with space in name</a></h2>
<h1 id="file-with-space"><a class="header" href="#file-with-space">File With Space</a></h1>
<p>This file name contains a space.</p>
"##]],
        )
        .check_main_file(
            "book/relative/includes.html",
            str![[r##"
<h1 id="relative-includes"><a class="header" href="#relative-includes">Relative Includes</a></h1>
<h2 id="sample"><a class="header" href="#sample">Sample</a></h2>
<p>This is a sample include.</p>
"##]],
        );
}

// Tests for multiline includes.
// Additional testing for gh issues #619, #1127, #1564, #1626, and #2521.
#[test]
fn multiline_include() {
    BookTest::from_dir("includes/all_includes")
        .check_main_file(
            "book/multiline.html",
            file!["includes/all_includes/expected/multiline.html"],
        )
        .check_main_file(
            "book/multiline/issues.html",
            file!["includes/all_includes/expected/multiline-issues.html"],
        );
}

// Checks for anchored includes.
#[test]
fn anchored_include() {
    BookTest::from_dir("includes/all_includes").check_main_file(
        "book/anchors.html",
        str![[r##"
<h1 id="include-anchors"><a class="header" href="#include-anchors">Include Anchors</a></h1>
<pre class="playground"><code class="language-rust"><span class="boring">#![allow(unused)]
</span><span class="boring">fn main() {
</span>let x = 1;
<span class="boring">}</span></code></pre>
"##]],
    );
}

// Checks that a recursive include fails the build.
#[test]
fn recursive_include() {
    BookTest::init(|_| {})
        .change_file(
            "src/chapter_1.md",
            "Around the world, around the world\n{{#include chapter_1.md}}",
        )
        .run("build", |cmd| {
            cmd.expect_failure().expect_stderr(str![[r#"
 INFO Book building has started
ERROR Stack depth exceeded for "{{#include chapter_1.md}}" in "chapter_1.md". Check for cyclic includes
 WARN Included from "{{#include chapter_1.md}}" in "chapter_1.md"
 WARN Included from "{{#include chapter_1.md}}" in "chapter_1.md"
 WARN Included from "{{#include chapter_1.md}}" in "chapter_1.md"
 WARN Included from "{{#include chapter_1.md}}" in "chapter_1.md"
 WARN Included from "{{#include chapter_1.md}}" in "chapter_1.md"
 WARN Included from "{{#include chapter_1.md}}" in "chapter_1.md"
 WARN Included from "{{#include chapter_1.md}}" in "chapter_1.md"
 WARN Included from "{{#include chapter_1.md}}" in "chapter_1.md"
 WARN Included from "{{#include chapter_1.md}}" in "chapter_1.md"
 WARN Included from "{{#include chapter_1.md}}" in "chapter_1.md"
ERROR One or more include links could not be resolved, see earlier log entries for details (set `preprocessor.links.warn-on-link-error = true` to only warn)

"#]]);
        });
}

// Checks that `warn-on-link-error` only warns about a recursive include and
// keeps the content expanded up to the depth limit.
#[test]
fn recursive_include_warn_on_link_error() {
    BookTest::init(|_| {})
        .change_file(
            "book.toml",
            "[preprocessor.links]\nwarn-on-link-error = true",
        )
        .change_file(
            "src/chapter_1.md",
            "Around the world, around the world\n{{#include chapter_1.md}}",
        )
        .run("build", |cmd| {
            cmd.expect_stderr(str![[r#"
 INFO Book building has started
 WARN Stack depth exceeded for "{{#include chapter_1.md}}" in "chapter_1.md". Check for cyclic includes
 WARN Included from "{{#include chapter_1.md}}" in "chapter_1.md"
 WARN Included from "{{#include chapter_1.md}}" in "chapter_1.md"
 WARN Included from "{{#include chapter_1.md}}" in "chapter_1.md"
 WARN Included from "{{#include chapter_1.md}}" in "chapter_1.md"
 WARN Included from "{{#include chapter_1.md}}" in "chapter_1.md"
 WARN Included from "{{#include chapter_1.md}}" in "chapter_1.md"
 WARN Included from "{{#include chapter_1.md}}" in "chapter_1.md"
 WARN Included from "{{#include chapter_1.md}}" in "chapter_1.md"
 WARN Included from "{{#include chapter_1.md}}" in "chapter_1.md"
 WARN Included from "{{#include chapter_1.md}}" in "chapter_1.md"
 WARN One or more include links could not be resolved, see earlier log entries for details
 INFO Running the html backend
 INFO HTML book written to `[ROOT]/book`

"#]]);
        })
        .check_main_file(
            "book/chapter_1.html",
            str![[r#"
<p>Around the world, around the world
Around the world, around the world
Around the world, around the world
Around the world, around the world
Around the world, around the world
Around the world, around the world
Around the world, around the world
Around the world, around the world
Around the world, around the world
Around the world, around the world
Around the world, around the world</p>
"#]],
        );
}

// Checks the behavior of `{{#playground}}` include.
#[test]
fn playground_include() {
    BookTest::from_dir("includes/all_includes")
        .check_main_file("book/playground.html",
            str![[r##"
<h1 id="playground-includes"><a class="header" href="#playground-includes">Playground Includes</a></h1>
<pre class="playground"><code class="language-rust">fn main() {
    println!("Hello World!");
<span class="boring">
</span><span class="boring">   // You can even hide lines! :D
</span><span class="boring">  println!("I am hidden! Expand the code snippet to see me");
</span>}</code></pre>
<h2 id="editable-playground"><a class="header" href="#editable-playground">Editable Playground</a></h2>
<pre class="playground"><code class="language-rust editable">fn main() {
    println!("Hello World!");
<span class="boring">
</span><span class="boring">   // You can even hide lines! :D
</span><span class="boring">  println!("I am hidden! Expand the code snippet to see me");
</span>}</code></pre>
"##]]);
}

// Checks the behavior of `{{#rustdoc_include}}`.
#[test]
fn rustdoc_include() {
    BookTest::from_dir("includes/all_includes")
        .check_main_file("book/rustdoc.html",
            str![[r##"
<h1 id="rustdoc-includes"><a class="header" href="#rustdoc-includes">Rustdoc Includes</a></h1>
<h2 id="rustdoc-include-adds-the-rest-of-the-file-as-hidden"><a class="header" href="#rustdoc-include-adds-the-rest-of-the-file-as-hidden">Rustdoc include adds the rest of the file as hidden</a></h2>
<pre class="playground"><code class="language-rust"><span class="boring">fn some_function() {
</span><span class="boring">    println!("some function");
</span><span class="boring">}
</span><span class="boring">
</span>fn main() {
    some_function();
    println!("some function called");
}</code></pre>
<h2 id="rustdoc-include-works-with-anchors-too"><a class="header" href="#rustdoc-include-works-with-anchors-too">Rustdoc include works with anchors too</a></h2>
<pre class="playground"><code class="language-rust"><span class="boring">fn some_other_function() {
</span><span class="boring">    println!("function body here");
</span><span class="boring">}
</span><span class="boring">
</span>fn main() {
    some_other_function();
}</code></pre>
"##]]);
}

// Checks that an unclosed quote in an include directive fails the build.
#[test]
fn unclosed_quote() {
    BookTest::init(|_| {})
        .change_file("src/chapter_1.md", "{{#include \"unclosed.md}}")
        .run("build", |cmd| {
            cmd.expect_failure().expect_stderr(str![[r#"
 INFO Book building has started
ERROR Error updating "{{#include "unclosed.md}}" in "chapter_1.md": unclosed quote in path
ERROR One or more include links could not be resolved, see earlier log entries for details (set `preprocessor.links.warn-on-link-error = true` to only warn)

"#]]);
        });
}

// Checks that an include of a missing file fails the build.
#[test]
fn missing_include() {
    BookTest::init(|_| {})
        .change_file("src/chapter_1.md", "{{#include missing.md}}")
        .run("build", |cmd| {
            cmd.expect_failure().expect_stderr(str![[r#"
 INFO Book building has started
ERROR Error updating "{{#include missing.md}}" in "chapter_1.md": could not read file for link "{{#include missing.md}}" ("[ROOT]/src/missing.md"): [NOT_FOUND]
ERROR One or more include links could not be resolved, see earlier log entries for details (set `preprocessor.links.warn-on-link-error = true` to only warn)

"#]]);
        });
}

// Checks that `warn-on-link-error` only warns about a missing include and
// keeps the raw link in the output.
#[test]
fn missing_include_warn_on_link_error() {
    BookTest::init(|_| {})
        .change_file(
            "book.toml",
            "[preprocessor.links]\nwarn-on-link-error = true",
        )
        .change_file("src/chapter_1.md", "{{#include missing.md}}")
        .run("build", |cmd| {
            cmd.expect_stderr(str![[r#"
 INFO Book building has started
 WARN Error updating "{{#include missing.md}}" in "chapter_1.md": could not read file for link "{{#include missing.md}}" ("[ROOT]/src/missing.md"): [NOT_FOUND]
 WARN One or more include links could not be resolved, see earlier log entries for details
 INFO Running the html backend
 INFO HTML book written to `[ROOT]/book`

"#]]);
        })
        .check_file_contains("book/chapter_1.html", "{{#include missing.md}}");
}

// Checks that a missing file in a nested include fails the build.
#[test]
fn missing_nested_include() {
    BookTest::init(|_| {})
        .change_file("src/chapter_1.md", "{{#include nested.md}}")
        .change_file("src/nested.md", "{{#include missing.md}}")
        .run("build", |cmd| {
            cmd.expect_failure().expect_stderr(str![[r#"
 INFO Book building has started
ERROR Error updating "{{#include missing.md}}" in "nested.md": could not read file for link "{{#include missing.md}}" ("[ROOT]/src/missing.md"): [NOT_FOUND]
 WARN Included from "{{#include nested.md}}" in "chapter_1.md"
ERROR One or more include links could not be resolved, see earlier log entries for details (set `preprocessor.links.warn-on-link-error = true` to only warn)

"#]]);
        });
}

// Checks that a missing file two includes deep logs the full include chain
// back to the chapter, without duplicating the error's cause.
#[test]
fn missing_double_nested_include() {
    BookTest::init(|_| {})
        .change_file("src/chapter_1.md", "{{#include nested.md}}")
        .change_file("src/nested.md", "{{#include nested2.md}}")
        .change_file("src/nested2.md", "{{#include missing.md}}")
        .run("build", |cmd| {
            cmd.expect_failure().expect_stderr(str![[r#"
 INFO Book building has started
ERROR Error updating "{{#include missing.md}}" in "nested2.md": could not read file for link "{{#include missing.md}}" ("[ROOT]/src/missing.md"): [NOT_FOUND]
 WARN Included from "{{#include nested2.md}}" in "nested.md"
 WARN Included from "{{#include nested.md}}" in "chapter_1.md"
ERROR One or more include links could not be resolved, see earlier log entries for details (set `preprocessor.links.warn-on-link-error = true` to only warn)

"#]]);
        });
}

// Checks that a `{{#rustdoc_include}}` of a missing file fails the build.
#[test]
fn missing_rustdoc_include() {
    BookTest::init(|_| {})
        .change_file("src/chapter_1.md", "{{#rustdoc_include missing.rs}}")
        .run("build", |cmd| {
            cmd.expect_failure().expect_stderr(str![[r#"
 INFO Book building has started
ERROR Error updating "{{#rustdoc_include missing.rs}}" in "chapter_1.md": could not read file for link "{{#rustdoc_include missing.rs}}" ("[ROOT]/src/missing.rs"): [NOT_FOUND]
ERROR One or more include links could not be resolved, see earlier log entries for details (set `preprocessor.links.warn-on-link-error = true` to only warn)

"#]]);
        });
}

// Checks that a `{{#playground}}` of a missing file fails the build.
#[test]
fn missing_playground() {
    BookTest::init(|_| {})
        .change_file("src/chapter_1.md", "{{#playground missing.rs}}")
        .run("build", |cmd| {
            cmd.expect_failure().expect_stderr(str![[r#"
 INFO Book building has started
ERROR Error updating "{{#playground missing.rs}}" in "chapter_1.md": could not read file for link "{{#playground missing.rs}}" ("[ROOT]/src/missing.rs"): [NOT_FOUND]
ERROR One or more include links could not be resolved, see earlier log entries for details (set `preprocessor.links.warn-on-link-error = true` to only warn)

"#]]);
        });
}

#[test]
fn include_with_params() {
    BookTest::from_dir("includes/all_includes")
        .check_main_file(
            "book/includes_with_params.html",
            str![[r##"
<h1 id="includes-with-parameters"><a class="header" href="#includes-with-parameters">Includes with parameters</a></h1>
<p>Sample</p>
<p>is is a sample include.</p>
<h2 id="file-with-space-in-name"><a class="header" href="#file-with-space-in-name">File with space in name</a></h2>
<p>File With Space</p>
<p>is file name contains a space.</p>
"##]],
        );
}

#[test]
fn anchors_with_params() {
    BookTest::from_dir("includes/all_includes").check_main_file(
        "book/anchors_with_params.html",
        str![[r##"
<h1 id="include-anchors-with-parameters"><a class="header" href="#include-anchors-with-parameters">Include Anchors With Parameters</a></h1>
<pre class="playground"><code class="language-rust"><span class="boring">#![allow(unused)]
</span><span class="boring">fn main() {
</span>println!("function body here");
<span class="boring">}</span></code></pre>
"##]],
    );
}

#[test]
fn rustdoc_include_with_params() {
    BookTest::from_dir("includes/all_includes")
        .check_main_file("book/rustdoc_with_params.html",
            str![[r##"
<h1 id="rustdoc-includes"><a class="header" href="#rustdoc-includes">Rustdoc Includes</a></h1>
<h2 id="rustdoc-include-adds-the-rest-of-the-file-as-hidden"><a class="header" href="#rustdoc-include-adds-the-rest-of-the-file-as-hidden">Rustdoc include adds the rest of the file as hidden</a></h2>
<pre class="playground"><code class="language-rust"><span class="boring">fn some_function() {
</span><span class="boring">    println!("some function");
</span><span class="boring">}
</span><span class="boring">
</span><span class="boring">fn main() {
</span>some_function();
println!("some function called");
<span class="boring">}</span></code></pre>
<h2 id="rustdoc-include-works-with-anchors-too"><a class="header" href="#rustdoc-include-works-with-anchors-too">Rustdoc include works with anchors too</a></h2>
<pre class="playground"><code class="language-rust"><span class="boring">fn some_other_function() {
</span>println!("function body here");
<span class="boring">}
</span><span class="boring">
</span><span class="boring">fn main() {
</span><span class="boring">    some_other_function();
</span><span class="boring">}</span></code></pre>
"##]]);
}

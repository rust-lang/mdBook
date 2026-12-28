use super::*;

#[test]
fn section_number_has_correct_dotted_representation() {
    let inputs = vec![
        (vec![0], "0."),
        (vec![1, 3], "1.3."),
        (vec![1, 2, 3], "1.2.3."),
    ];

    for (input, should_be) in inputs {
        let section_number = SectionNumber(input).to_string();
        assert_eq!(section_number, should_be);
    }
}

#[test]
fn book_iter_iterates_over_sequential_items() {
    let items = vec![
        BookItem::Chapter(Chapter {
            name: String::from("Chapter 1"),
            content: String::from("# Chapter 1"),
            ..Default::default()
        }),
        BookItem::Separator,
    ];
    let book = Book::new_with_items(items);

    let should_be: Vec<_> = book.items.iter().collect();

    let got: Vec<_> = book.iter().collect();

    assert_eq!(got, should_be);
}

#[test]
fn for_each_mut_visits_all_items() {
    let items = vec![
        BookItem::Chapter(Chapter {
            name: String::from("Chapter 1"),
            content: String::from("# Chapter 1"),
            number: None,
            path: Some(PathBuf::from("Chapter_1/index.md")),
            source_path: Some(PathBuf::from("Chapter_1/index.md")),
            parent_names: Vec::new(),
            sub_items: vec![
                BookItem::Chapter(Chapter::new(
                    "Hello World",
                    String::new(),
                    "Chapter_1/hello.md",
                    Vec::new(),
                )),
                BookItem::Separator,
                BookItem::Chapter(Chapter::new(
                    "Goodbye World",
                    String::new(),
                    "Chapter_1/goodbye.md",
                    Vec::new(),
                )),
            ],
        }),
        BookItem::Separator,
    ];
    let mut book = Book::new_with_items(items);

    let num_items = book.iter().count();
    let mut visited = 0;

    book.for_each_mut(|_| visited += 1);

    assert_eq!(visited, num_items);
}

#[test]
fn try_for_each_mut_visits_all_items() {
    let mut parent = Chapter::new("Parent", String::new(), "parent.md", Vec::new());
    parent.sub_items.push(BookItem::Separator);
    let mut book = Book::new_with_items(vec![BookItem::Chapter(parent)]);

    let result = book.try_for_each_mut(|item| {
        match item {
            BookItem::Separator => *item = BookItem::PartTitle("Part 1".into()),
            BookItem::Chapter(ch) => ch.name.push_str(" [edited]"),
            BookItem::PartTitle(_) => panic!("unexpected part title"),
        }
        Ok::<_, ()>(())
    });

    assert_eq!(result, Ok(()));

    let parent = book.chapters().next().unwrap();
    assert_eq!(parent.name, "Parent [edited]");
    assert_eq!(parent.sub_items, [BookItem::PartTitle("Part 1".into())]);
}

#[test]
fn try_for_each_mut_stops_at_nested_error() {
    let mut parent = Chapter::new("Parent", String::new(), "parent.md", Vec::new());
    parent.sub_items.push(BookItem::Separator);
    let mut book = Book::new_with_items(vec![
        BookItem::Chapter(parent),
        BookItem::PartTitle("Next".into()),
    ]);

    // The nested separator is visited before its parent.
    let result = book.try_for_each_mut(|item| match item {
        BookItem::Separator => Err("stop"),
        _ => panic!("visited an item after the error"),
    });

    assert_eq!(result, Err("stop"));
}

#[test]
fn try_for_each_chapter_mut_visits_nested_chapters() {
    let mut parent = Chapter::new("Parent", String::new(), "parent.md", Vec::new());
    let child = Chapter::new("Child", String::new(), "child.md", Vec::new());
    parent.sub_items.push(BookItem::Chapter(child));
    let mut book = Book::new_with_items(vec![BookItem::Chapter(parent)]);

    let result = book.try_for_each_chapter_mut(|ch| {
        ch.content.push_str(&ch.name);
        Ok::<_, ()>(())
    });

    assert_eq!(result, Ok(()));

    let contents: Vec<_> = book.chapters().map(|ch| ch.content.as_str()).collect();
    assert_eq!(contents, ["Parent", "Child"]);
}

#[test]
fn try_for_each_chapter_mut_stops_at_first_error() {
    let mut parent = Chapter::new("Parent", String::new(), "parent.md", Vec::new());
    let mut draft = Chapter::new_draft("Draft", Vec::new());
    let child = Chapter::new("Child", String::new(), "child.md", Vec::new());
    draft.sub_items.push(BookItem::Chapter(child));
    parent.sub_items.push(BookItem::Chapter(draft));

    let next = Chapter::new("Next", String::new(), "next.md", Vec::new());
    let mut book = Book::new_with_items(vec![BookItem::Chapter(parent), BookItem::Chapter(next)]);

    // Skipping a draft should still visit its non-draft subchapters.
    let result = book.try_for_each_chapter_mut(|ch| match ch.name.as_str() {
        "Child" => {
            ch.content.push_str("updated");
            Ok(())
        }
        "Parent" => Err("stop"),
        _ => panic!("unexpected chapter: {}", ch.name),
    });

    assert_eq!(result, Err("stop"));

    // The error should leave the earlier edit intact.
    let child = book.chapters().find(|ch| ch.name == "Child").unwrap();
    assert_eq!(child.content, "updated");
}

#[test]
fn iterate_over_nested_book_items() {
    let items = vec![
        BookItem::Chapter(Chapter {
            name: String::from("Chapter 1"),
            content: String::from("# Chapter 1"),
            number: None,
            path: Some(PathBuf::from("Chapter_1/index.md")),
            source_path: Some(PathBuf::from("Chapter_1/index.md")),
            parent_names: Vec::new(),
            sub_items: vec![
                BookItem::Chapter(Chapter::new(
                    "Hello World",
                    String::new(),
                    "Chapter_1/hello.md",
                    Vec::new(),
                )),
                BookItem::Separator,
                BookItem::Chapter(Chapter::new(
                    "Goodbye World",
                    String::new(),
                    "Chapter_1/goodbye.md",
                    Vec::new(),
                )),
            ],
        }),
        BookItem::Separator,
    ];
    let book = Book::new_with_items(items);

    let got: Vec<_> = book.iter().collect();

    assert_eq!(got.len(), 5);

    // checking the chapter names are in the order should be sufficient here...
    let chapter_names: Vec<String> = got
        .into_iter()
        .filter_map(|i| match *i {
            BookItem::Chapter(ref ch) => Some(ch.name.clone()),
            _ => None,
        })
        .collect();
    let should_be: Vec<_> = vec![
        String::from("Chapter 1"),
        String::from("Hello World"),
        String::from("Goodbye World"),
    ];

    assert_eq!(chapter_names, should_be);
}

#[test]
fn chapters_mut_thin_visits_nested_chapters() {
    let items = vec![BookItem::Chapter(Chapter {
        name: String::from("Chapter 1"),
        content: String::from("# Chapter 1"),
        number: None,
        path: Some(PathBuf::from("Chapter_1/index.md")),
        source_path: Some(PathBuf::from("Chapter_1/index.md")),
        parent_names: Vec::new(),
        sub_items: vec![
            BookItem::Chapter(Chapter::new(
                "Hello World",
                String::from("hello"),
                "Chapter_1/hello.md",
                Vec::new(),
            )),
            BookItem::Chapter(Chapter::new(
                "Goodbye World",
                String::from("goodbye"),
                "Chapter_1/goodbye.md",
                Vec::new(),
            )),
        ],
    })];
    let mut book = Book::new_with_items(items);

    let mut chapters = book.chapters_mut_thin();
    assert_eq!(chapters.len(), 3);

    chapters[0].name.push_str(" updated");
    chapters[1].content.push_str(" world");

    drop(chapters);

    let chapter_names: Vec<_> = book
        .iter()
        .filter_map(|item| match item {
            BookItem::Chapter(chapter) => Some(chapter.name.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(chapter_names[0], "Chapter 1 updated");

    let chapter_contents: Vec<_> = book
        .iter()
        .filter_map(|item| match item {
            BookItem::Chapter(chapter) => Some(chapter.content.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(chapter_contents[1], "hello world");
}

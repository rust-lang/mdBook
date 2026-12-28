//! A tree structure representing a book.

use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::convert::Infallible;
use std::fmt::{self, Display, Formatter};
use std::ops::{Deref, DerefMut};
use std::path::PathBuf;

#[cfg(test)]
mod tests;

/// A tree structure representing a book.
///
/// A book is just a collection of [`BookItems`] which are accessible by
/// either iterating (immutably) over the book with [`iter()`], or recursively
/// applying a closure to each item to mutate the chapters, using
/// [`for_each_mut()`].
///
/// [`iter()`]: #method.iter
/// [`for_each_mut()`]: #method.for_each_mut
#[allow(
    clippy::exhaustive_structs,
    reason = "This cannot be extended without breaking preprocessors."
)]
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Book {
    /// The items in this book.
    pub items: Vec<BookItem>,
}

impl Book {
    /// Create an empty book.
    pub fn new() -> Self {
        Default::default()
    }

    /// Creates a new book with the given items.
    pub fn new_with_items(items: Vec<BookItem>) -> Book {
        Book { items }
    }

    /// Get a depth-first iterator over the items in the book.
    pub fn iter(&self) -> BookItems<'_> {
        BookItems {
            items: self.items.iter().collect(),
        }
    }

    /// A depth-first iterator over each [`Chapter`], skipping draft chapters.
    pub fn chapters(&self) -> impl Iterator<Item = &Chapter> {
        self.iter().filter_map(|item| match item {
            BookItem::Chapter(ch) if !ch.is_draft_chapter() => Some(ch),
            _ => None,
        })
    }

    /// Recursively apply a closure to each item in the book, allowing you to
    /// mutate them.
    ///
    /// # Note
    ///
    /// Unlike the `iter()` method, this requires a closure instead of returning
    /// an iterator. This is because using iterators can possibly allow you
    /// to have iterator invalidation errors.
    pub fn for_each_mut<F>(&mut self, mut func: F)
    where
        F: FnMut(&mut BookItem),
    {
        let Ok(()) = self.try_for_each_mut(|item| {
            func(item);
            Ok::<_, Infallible>(())
        });
    }

    /// Like [`for_each_mut`](Self::for_each_mut), but stops at the first error.
    pub fn try_for_each_mut<F, E>(&mut self, mut func: F) -> Result<(), E>
    where
        F: FnMut(&mut BookItem) -> Result<(), E>,
    {
        try_for_each_mut(&mut func, &mut self.items)
    }

    /// Recursively apply a closure to each non-draft chapter in the book,
    /// allowing you to mutate them.
    pub fn for_each_chapter_mut<F>(&mut self, mut func: F)
    where
        F: FnMut(&mut Chapter),
    {
        let Ok(()) = self.try_for_each_chapter_mut(|ch| {
            func(ch);
            Ok::<_, Infallible>(())
        });
    }

    /// Like [`for_each_chapter_mut`](Self::for_each_chapter_mut), but stops at
    /// the first error.
    pub fn try_for_each_chapter_mut<F, E>(&mut self, mut func: F) -> Result<(), E>
    where
        F: FnMut(&mut Chapter) -> Result<(), E>,
    {
        self.try_for_each_mut(|item| match item {
            BookItem::Chapter(ch) if !ch.is_draft_chapter() => func(ch),
            _ => Ok(()),
        })
    }

    /// Recursively collect all chapters in the book as mutable thin references,
    /// allowing you to mutate them in parallel.
    ///
    /// ```
    /// use rayon::iter::{IntoParallelRefMutIterator, ParallelIterator};
    /// # use mdbook_core::book::{Book, BookItem, Chapter};
    /// # let mut chapter = Chapter::new("Chapter 1", String::new(), "1.md", vec![]);
    /// # let mut section = Chapter::new("Section 1.1", String::new(), "1/1.md", vec![]);
    /// # let subsection = Chapter::new("Subsection 1.1.1", String::new(), "1/1/1.md", vec![]);
    /// # section.sub_items.push(BookItem::Chapter(subsection));
    /// # chapter.sub_items.push(BookItem::Chapter(section));
    /// # let mut book = Book::new_with_items(vec![BookItem::Chapter(chapter)]);
    /// book.chapters_mut_thin()
    ///     .par_iter_mut()
    ///     .for_each(|chapter| chapter.name.push_str(" [edited]"));
    /// assert!(book.chapters().all(|chapter| chapter.name.ends_with(" [edited]")));
    /// ```
    pub fn chapters_mut_thin(&mut self) -> Vec<ChapterMutThin<'_>> {
        let mut chapters_thin = Vec::new();
        chapters_mut_thin(&mut self.items, &mut chapters_thin);
        chapters_thin
    }

    /// Append a `BookItem` to the `Book`.
    pub fn push_item<I: Into<BookItem>>(&mut self, item: I) -> &mut Self {
        self.items.push(item.into());
        self
    }
}

fn try_for_each_mut<'a, F, I, E>(func: &mut F, items: I) -> Result<(), E>
where
    F: FnMut(&mut BookItem) -> Result<(), E>,
    I: IntoIterator<Item = &'a mut BookItem>,
{
    for item in items {
        if let BookItem::Chapter(ch) = item {
            try_for_each_mut(func, &mut ch.sub_items)?;
        }

        func(item)?;
    }

    Ok(())
}

/// Collect all chapters in the book.
fn chapters_mut_thin<'a>(items: &'a mut [BookItem], accumulator: &mut Vec<ChapterMutThin<'a>>) {
    items.iter_mut().for_each(move |item| {
        if let BookItem::Chapter(Chapter {
            name,
            content,
            number,
            sub_items,
            path,
            source_path,
            parent_names,
        }) = item
        {
            accumulator.push(ChapterMutThin {
                name,
                content,
                number,
                path,
                source_path,
                parent_names,
            });
            chapters_mut_thin(sub_items, accumulator);
        }
    })
}

/// Enum representing any type of item which can be added to a book.
#[allow(
    clippy::exhaustive_enums,
    reason = "This cannot be extended without breaking preprocessors."
)]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum BookItem {
    /// A nested chapter.
    Chapter(Chapter),
    /// A section separator.
    Separator,
    /// A part title.
    PartTitle(String),
}

impl From<Chapter> for BookItem {
    fn from(other: Chapter) -> BookItem {
        BookItem::Chapter(other)
    }
}

/// The representation of a "chapter", usually mapping to a single file on
/// disk however it may contain multiple sub-chapters.
#[allow(
    clippy::exhaustive_structs,
    reason = "This cannot be extended without breaking preprocessors."
)]
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Chapter {
    /// The chapter's name.
    pub name: String,
    /// The chapter's contents.
    pub content: String,
    /// The chapter's section number, if it has one.
    pub number: Option<SectionNumber>,
    /// Nested items.
    pub sub_items: Vec<BookItem>,
    /// The chapter's location, relative to the `SUMMARY.md` file.
    ///
    /// **Note**: After the index preprocessor runs, any README files will be
    /// modified to be `index.md`. If you need access to the actual filename
    /// on disk, use [`Chapter::source_path`] instead.
    ///
    /// This is `None` for a draft chapter.
    pub path: Option<PathBuf>,
    /// The chapter's source file, relative to the `SUMMARY.md` file.
    ///
    /// **Note**: Beware that README files will internally be treated as
    /// `index.md` via the [`Chapter::path`] field. The `source_path` field
    /// exists if you need access to the true file path.
    ///
    /// This is `None` for a draft chapter, or a synthetically generated
    /// chapter that has no file on disk.
    pub source_path: Option<PathBuf>,
    /// An ordered list of the names of each chapter above this one in the hierarchy.
    pub parent_names: Vec<String>,
}

impl Chapter {
    /// Create a new chapter with the provided content.
    pub fn new<P: Into<PathBuf>>(
        name: &str,
        content: String,
        p: P,
        parent_names: Vec<String>,
    ) -> Chapter {
        let path: PathBuf = p.into();
        Chapter {
            name: name.to_string(),
            content,
            path: Some(path.clone()),
            source_path: Some(path),
            parent_names,
            ..Default::default()
        }
    }

    /// Create a new draft chapter that is not attached to a source markdown file (and thus
    /// has no content).
    pub fn new_draft(name: &str, parent_names: Vec<String>) -> Self {
        Chapter {
            name: name.to_string(),
            content: String::new(),
            path: None,
            source_path: None,
            parent_names,
            ..Default::default()
        }
    }

    /// Check if the chapter is a draft chapter, meaning it has no path to a source markdown file.
    pub fn is_draft_chapter(&self) -> bool {
        self.path.is_none()
    }
}

/// A thin mutable reference to a chapter for parallel book patching.
#[non_exhaustive]
pub struct ChapterMutThin<'a> {
    /// The chapter's name.
    pub name: &'a mut String,
    /// The chapter's contents.
    pub content: &'a mut String,
    /// The chapter's section number, if it has one.
    pub number: &'a mut Option<SectionNumber>,
    /// The chapter's location, relative to the `SUMMARY.md` file.
    pub path: &'a mut Option<PathBuf>,
    /// The chapter's source file, relative to the `SUMMARY.md` file.
    pub source_path: &'a mut Option<PathBuf>,
    /// An ordered list of the names of each chapter above this one in the hierarchy.
    pub parent_names: &'a mut Vec<String>,
}

impl ChapterMutThin<'_> {
    /// Check if the chapter is a draft chapter, meaning it has no path to a source markdown file.
    pub fn is_draft_chapter(&self) -> bool {
        self.path.is_none()
    }
}

impl Display for Chapter {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        if let Some(ref section_number) = self.number {
            write!(f, "{section_number} ")?;
        }

        write!(f, "{}", self.name)
    }
}

/// A section number like "1.2.3", basically just a newtype'd `Vec<u32>` with
/// a pretty `Display` impl.
#[derive(Debug, PartialEq, Clone, Default, Serialize, Deserialize)]
pub struct SectionNumber(Vec<u32>);

impl SectionNumber {
    /// Creates a new [`SectionNumber`].
    pub fn new(numbers: impl Into<Vec<u32>>) -> SectionNumber {
        SectionNumber(numbers.into())
    }
}

impl Display for SectionNumber {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        if self.0.is_empty() {
            write!(f, "0")
        } else {
            for item in &self.0 {
                write!(f, "{item}.")?;
            }
            Ok(())
        }
    }
}

impl Deref for SectionNumber {
    type Target = Vec<u32>;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for SectionNumber {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl FromIterator<u32> for SectionNumber {
    fn from_iter<I: IntoIterator<Item = u32>>(it: I) -> Self {
        SectionNumber(it.into_iter().collect())
    }
}

/// A depth-first iterator over the items in a book.
///
/// # Note
///
/// This struct shouldn't be created directly, instead prefer the
/// [`Book::iter()`] method.
pub struct BookItems<'a> {
    items: VecDeque<&'a BookItem>,
}

impl<'a> Iterator for BookItems<'a> {
    type Item = &'a BookItem;

    fn next(&mut self) -> Option<Self::Item> {
        let item = self.items.pop_front();

        if let Some(BookItem::Chapter(ch)) = item {
            // if we wanted a breadth-first iterator we'd `extend()` here
            for sub_item in ch.sub_items.iter().rev() {
                self.items.push_front(sub_item);
            }
        }

        item
    }
}

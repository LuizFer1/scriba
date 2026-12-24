//! Lógica do Scriba sem dependência de interface.

pub mod atomic;
pub mod blocks;
pub mod cache;
pub mod dates;
pub mod frontmatter;
pub mod ids;
pub mod index;
pub mod lenient;
pub mod links;
pub mod markup;
pub mod paste;
pub mod preview;
pub mod search;
pub mod text_stats;
pub mod update;
pub mod uri;
pub mod vault;

#[cfg(test)]
mod boundaries_tests;

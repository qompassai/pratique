//! pratique — an enforcement gate over lane-separated rule packs.
//!
//! The engine is generic: a pure [`core::decide`] over one loaded
//! [`rules::LoadedPack`], an append-only [`audit`] log, an MCP stdio
//! surface ([`mcp`], rmcp behind the era guard [`guard`]), and
//! configuration ([`config`]) as the only mode-flip mechanism. No lane- or content-specific rule lives in code;
//! everything rule-like arrives as pack data.

#![forbid(unsafe_code)]

pub mod audit;
pub mod config;
pub mod core;
pub mod guard;
pub mod matching;
pub mod mcp;
pub mod rules;
pub mod status;

//! Web search through the embedded SearXNG, YouTube search, and the MCP
//! tools that offer them to a model.

#![cfg_attr(not(test), deny(clippy::too_many_lines))]

pub mod config;
pub mod mcp;
pub mod search;
pub mod youtube;

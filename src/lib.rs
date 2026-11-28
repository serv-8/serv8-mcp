// SPDX-FileCopyrightText: Copyright Logically Magic Inc. <hello@logicallymagic.com>
// SPDX-FileCopyrightText: Copyright Hamid Jahanzad <Hamid@Jahanzad.com>
// SPDX-FileCopyrightText: Copyright Contributors to the Serv8:MCP
// SPDX-License-Identifier: Apache-2.0

//! Sentin8 Serv8:MCP - the stateless Model Context Protocol surface.
//!
//! The adapter holds no tables, no cache of domain facts and no authorization
//! state. Every tool maps to an existing public endpoint on an owning service,
//! called with the caller's own identity, so the Shield decision and the audit
//! entry are identical to a direct call.

#![deny(missing_docs)]

/// Pure domain logic: the protocol contract and the exposure rules.
pub mod admin;
pub mod domain;
/// HTTP handlers.
pub mod handlers;
/// OpenAPI spec assembly.
pub mod openapi;
/// Service self-registration declarations.
pub mod registration;
/// The declared tool registry.
pub mod registry;
/// Axum router and state construction.
pub mod server;

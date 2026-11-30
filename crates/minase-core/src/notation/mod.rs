//! Textual notations for chu shogi positions and moves.
//!
//! This module provides parsing and formatting for three external formats:
//!
//! - [`sfen`]: Two-field shogiops-compatible SFEN (Shogi Forsyth-Edwards Notation) and
//!   extended SFEN carrying lion-capture state, move number, and deferred promotion rights.
//! - [`usi`]: Lishogi-style extended USI (Universal Shogi Interface) move notation, including
//!   two-stage moves, stationary captures (*igui*), and pass-like adjacent round-trip moves
//!   (*jitto*).
//! - [`cecp`]: Multi-leg CECP (Chess Engine Communication Protocol) move notation used by
//!   XBoard and HaChu.

pub mod cecp;
pub mod sfen;
pub mod usi;

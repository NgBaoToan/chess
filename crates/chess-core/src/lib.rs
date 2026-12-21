//! # chess-core
//!
//! A complete chess library and engine written in safe Rust:
//!
//! * bitboard board representation with compile-time attack tables,
//! * fully legal move generation (verified with perft),
//! * FEN, UCI, SAN and PGN support,
//! * draw detection (stalemate, threefold repetition, fifty-move rule,
//!   insufficient material),
//! * an alpha-beta search engine with a tapered evaluation,
//! * skill levels for human-friendly opponents.
//!
//! It has no dependencies and compiles to WebAssembly.
//!
//! ```
//! use chess_core::{Game, Searcher, Limits};
//! let mut game = Game::new();
//! game.play_san("e4").unwrap();
//! let mut engine = Searcher::new(8);
//! let r = engine.search(game.position(), &game.hash_history(), &Limits::depth(4), &mut |_| {});
//! assert!(game.legal_moves().contains(r.best_move));
//! ```

#![forbid(unsafe_code)]

pub mod bitboard;
pub mod eval;
pub mod game;
pub mod movegen;
pub mod notation;
pub mod opening;
pub mod position;
pub mod search;
pub mod skill;
pub mod tt;
pub mod types;
mod zobrist;

pub use game::{Game, GameError, Outcome, PlayedMove};
pub use movegen::{legal_moves, perft};
pub use notation::{parse_san, parse_uci, to_san};
pub use position::{FenError, Position, START_FEN};
pub use search::{Limits, SearchInfo, SearchResult, Searcher, mate_in};
pub use types::{Color, Move, Piece, PieceKind, Square};

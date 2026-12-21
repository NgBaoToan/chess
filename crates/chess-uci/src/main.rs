//! `rustchess`: a UCI chess engine built on `chess-core`.
//!
//! Works with any UCI GUI (Cute Chess, Arena, BanksiaGUI, En Croissant…).
//! Extra commands: `d` (show board), `perft <depth>`, `eval`, `bench`.

use chess_core::eval::evaluate_white;
use chess_core::movegen::divide;
use chess_core::search::{Limits, SearchInfo, Searcher, mate_in};
use chess_core::{Game, Position, START_FEN};
use std::io::{self, BufRead, Write};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::Instant;

const NAME: &str = "RustChess";
const DEFAULT_HASH_MB: usize = 64;

fn format_score(score: i32) -> String {
    match mate_in(score) {
        Some(m) => format!("mate {m}"),
        None => format!("cp {score}"),
    }
}

fn print_info(info: &SearchInfo) {
    let pv: Vec<String> = info.pv.iter().map(|m| m.to_uci()).collect();
    println!(
        "info depth {} seldepth {} score {} nodes {} nps {} hashfull {} time {} pv {}",
        info.depth,
        info.seldepth,
        format_score(info.score),
        info.nodes,
        info.nps,
        info.hashfull,
        info.time_ms,
        pv.join(" ")
    );
    let _ = io::stdout().flush();
}

struct Engine {
    game: Game,
    searcher: Option<Searcher>,
    worker: Option<JoinHandle<Searcher>>,
    stop: Arc<AtomicBool>,
    hash_mb: usize,
}

impl Engine {
    fn new() -> Engine {
        let stop = Arc::new(AtomicBool::new(false));
        let mut s = Searcher::new(DEFAULT_HASH_MB);
        s.set_stop_flag(stop.clone());
        Engine { game: Game::new(), searcher: Some(s), worker: None, stop, hash_mb: DEFAULT_HASH_MB }
    }

    /// Waits for a running search and takes the searcher back.
    fn join(&mut self) {
        if let Some(h) = self.worker.take() {
            match h.join() {
                Ok(s) => self.searcher = Some(s),
                Err(_) => {
                    let mut s = Searcher::new(self.hash_mb);
                    s.set_stop_flag(self.stop.clone());
                    self.searcher = Some(s);
                }
            }
        }
    }

    fn stop_and_join(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.join();
    }

    fn position(&mut self, args: &[&str]) {
        let i;
        let fen = if args.first() == Some(&"startpos") {
            i = 1;
            START_FEN.to_string()
        } else if args.first() == Some(&"fen") {
            let end = args.iter().position(|&a| a == "moves").unwrap_or(args.len());
            i = end;
            args[1..end].join(" ")
        } else {
            return;
        };
        let mut game = match Game::from_fen(&fen) {
            Ok(g) => g,
            Err(e) => {
                println!("info string invalid position: {e}");
                return;
            }
        };
        if args.get(i) == Some(&"moves") {
            for m in &args[i + 1..] {
                if let Err(e) = game.play_uci(m) {
                    println!("info string {e}");
                    break;
                }
            }
        }
        self.game = game;
    }

    fn go(&mut self, args: &[&str]) {
        self.stop_and_join();
        let mut limits = Limits::default();
        let (mut wtime, mut btime, mut winc, mut binc, mut mtg) = (None, None, 0, 0, None);
        let mut infinite = false;
        let num = |i: usize| args.get(i + 1).and_then(|v| v.parse::<u64>().ok());
        for (i, a) in args.iter().enumerate() {
            match *a {
                "depth" => limits.depth = num(i).map(|d| d as i32),
                "movetime" => limits.movetime_ms = num(i),
                "nodes" => limits.nodes = num(i),
                "wtime" => wtime = num(i),
                "btime" => btime = num(i),
                "winc" => winc = num(i).unwrap_or(0),
                "binc" => binc = num(i).unwrap_or(0),
                "movestogo" => mtg = num(i),
                "infinite" => infinite = true,
                _ => {}
            }
        }
        let white = self.game.position().side_to_move() == chess_core::Color::White;
        let (time, inc) = if white { (wtime, winc) } else { (btime, binc) };
        if let (Some(t), None, false) = (time, limits.movetime_ms, infinite) {
            let clock = Limits::from_clock(t, inc, mtg);
            limits.movetime_ms = clock.movetime_ms;
            limits.soft_ms = clock.soft_ms;
        }

        let pos = self.game.position().clone();
        let history = self.game.hash_history();
        let mut searcher = self.searcher.take().expect("searcher available");
        self.stop.store(false, Ordering::Relaxed);
        let stop = self.stop.clone();
        self.worker = Some(std::thread::spawn(move || {
            let r = searcher.search(&pos, &history, &limits, &mut print_info);
            // In infinite mode the GUI expects bestmove only after "stop".
            while infinite && !stop.load(Ordering::Relaxed) {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            if r.best_move.is_null() {
                println!("bestmove 0000");
            } else if let Some(p) = r.ponder {
                println!("bestmove {} ponder {}", r.best_move, p);
            } else {
                println!("bestmove {}", r.best_move);
            }
            let _ = io::stdout().flush();
            searcher
        }));
    }

    fn bench(&mut self) {
        self.stop_and_join();
        self.stop.store(false, Ordering::Relaxed);
        let fens = [
            START_FEN,
            "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1",
            "8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w - - 0 1",
            "r4rk1/1pp1qppp/p1np1n2/2b1p1B1/2B1P1b1/P1NP1N2/1PP1QPPP/R4RK1 w - - 0 10",
            "rnbq1k1r/pp1Pbppp/2p5/8/2B5/8/PPP1NnPP/RNBQK2R w KQ - 1 8",
            "6k1/5ppp/8/8/8/8/5PPP/3QR1K1 w - - 0 1",
        ];
        let s = self.searcher.as_mut().expect("searcher");
        let start = Instant::now();
        let mut nodes = 0;
        for fen in fens {
            s.clear();
            let pos = Position::from_fen(fen).expect("bench FEN");
            let r = s.search(&pos, &[], &Limits::depth(10), &mut |_| {});
            nodes += r.nodes;
            println!("{fen}: bestmove {} score {} nodes {}", r.best_move, format_score(r.score), r.nodes);
        }
        let ms = start.elapsed().as_millis().max(1) as u64;
        println!("{nodes} nodes {ms} ms {} nps", nodes * 1000 / ms);
    }

    fn handle(&mut self, line: &str) -> bool {
        let parts: Vec<&str> = line.split_whitespace().collect();
        let Some((&cmd, args)) = parts.split_first() else { return true };
        match cmd {
            "uci" => {
                println!("id name {NAME} {}", env!("CARGO_PKG_VERSION"));
                println!("id author Nguyen Bao Toan");
                println!("option name Hash type spin default {DEFAULT_HASH_MB} min 1 max 4096");
                println!("option name Clear Hash type button");
                println!("uciok");
            }
            "isready" => println!("readyok"),
            "ucinewgame" => {
                self.stop_and_join();
                self.game = Game::new();
                if let Some(s) = self.searcher.as_mut() {
                    s.clear();
                }
            }
            "setoption" => {
                self.stop_and_join();
                let text = args.join(" ");
                if let Some(rest) = text.strip_prefix("name Hash value ") {
                    if let Ok(mb) = rest.trim().parse::<usize>() {
                        self.hash_mb = mb.clamp(1, 4096);
                        if let Some(s) = self.searcher.as_mut() {
                            s.resize_tt(self.hash_mb);
                        }
                    }
                } else if text.starts_with("name Clear Hash") {
                    if let Some(s) = self.searcher.as_mut() {
                        s.clear();
                    }
                }
            }
            "position" => {
                self.stop_and_join();
                self.position(args);
            }
            "go" => {
                if args.first() == Some(&"perft") {
                    let d = args.get(1).and_then(|v| v.parse().ok()).unwrap_or(1);
                    self.perft(d);
                } else {
                    self.go(args);
                }
            }
            "stop" => self.stop_and_join(),
            "ponderhit" => {}
            "quit" => {
                self.stop_and_join();
                return false;
            }
            "d" => print!("{}", self.game.position().pretty()),
            "eval" => {
                let b = evaluate_white(self.game.position());
                println!("{b:#?}");
            }
            "perft" => {
                let d = args.first().and_then(|v| v.parse().ok()).unwrap_or(1);
                self.perft(d);
            }
            "bench" => self.bench(),
            _ => println!("info string unknown command: {cmd}"),
        }
        let _ = io::stdout().flush();
        true
    }

    fn perft(&mut self, depth: u32) {
        let start = Instant::now();
        let mut total = 0;
        for (m, n) in divide(self.game.position(), depth) {
            println!("{m}: {n}");
            total += n;
        }
        let ms = start.elapsed().as_millis().max(1) as u64;
        println!("\nNodes searched: {total} ({ms} ms, {} nps)", total * 1000 / ms);
    }
}

fn main() {
    let mut engine = Engine::new();
    let args: Vec<String> = std::env::args().skip(1).collect();
    if !args.is_empty() {
        // One-shot mode, e.g. `rustchess bench` or `rustchess perft 5`.
        engine.handle(&args.join(" "));
        engine.join();
        return;
    }
    let stdin = io::stdin();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        if !engine.handle(line.trim()) {
            break;
        }
    }
    engine.stop_and_join();
}

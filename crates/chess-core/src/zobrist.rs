//! Zobrist hashing keys, generated at compile time from a fixed seed so that
//! hashes are identical on every platform (native and WebAssembly).

struct Keys {
    pieces: [[[u64; 64]; 6]; 2],
    castling: [u64; 16],
    ep_file: [u64; 8],
    side: u64,
}

const fn splitmix(state: u64) -> (u64, u64) {
    let s = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = s;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    (s, z ^ (z >> 31))
}

const fn build() -> Keys {
    let mut k = Keys { pieces: [[[0; 64]; 6]; 2], castling: [0; 16], ep_file: [0; 8], side: 0 };
    let mut state = 0xC0FF_EE15_DEAD_BEEFu64;
    let mut c = 0;
    while c < 2 {
        let mut p = 0;
        while p < 6 {
            let mut s = 0;
            while s < 64 {
                let (ns, v) = splitmix(state);
                state = ns;
                k.pieces[c][p][s] = v;
                s += 1;
            }
            p += 1;
        }
        c += 1;
    }
    // Castling: one key per right, combined by XOR for each of the 16 states.
    let mut rights = [0u64; 4];
    let mut i = 0;
    while i < 4 {
        let (ns, v) = splitmix(state);
        state = ns;
        rights[i] = v;
        i += 1;
    }
    let mut mask = 0;
    while mask < 16 {
        let mut v = 0;
        let mut b = 0;
        while b < 4 {
            if mask & (1 << b) != 0 {
                v ^= rights[b];
            }
            b += 1;
        }
        k.castling[mask] = v;
        mask += 1;
    }
    let mut f = 0;
    while f < 8 {
        let (ns, v) = splitmix(state);
        state = ns;
        k.ep_file[f] = v;
        f += 1;
    }
    let (_, v) = splitmix(state);
    k.side = v;
    k
}

const KEYS: Keys = build();

#[inline]
pub fn piece(color: usize, kind: usize, sq: usize) -> u64 {
    KEYS.pieces[color][kind][sq]
}

#[inline]
pub fn castling(rights: u8) -> u64 {
    KEYS.castling[(rights & 15) as usize]
}

#[inline]
pub fn ep_file(file: u8) -> u64 {
    KEYS.ep_file[file as usize]
}

#[inline]
pub fn side() -> u64 {
    KEYS.side
}

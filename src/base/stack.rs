// Author: spicyzhug@gmail.com
// Copyright: lituus-io, all rights reserved
//
//! Room to recurse.
//!
//! The walks over a parsed statement (binding, emitting, fingerprinting,
//! lineage) recurse along its tree. Nesting is bounded by the parser, but a
//! chain written flat (`a OR b OR c ...`, `SELECT ... UNION ALL SELECT ...`,
//! `t JOIN u JOIN v ...`) is a tree as deep as it is long, and a thousand
//! terms overflow a 2 MiB thread stack: an abort of the whole process, which
//! no caller can catch.
//!
//! The parser records the height of what it parsed and refuses a statement
//! past its limit as an ordinary parse error. [`deep`] runs a walk over a
//! tall statement on a stack sized for it; every other statement runs where
//! it is called, at no cost.

use std::sync::Mutex;

/// Tallest tree walked on the caller's own stack. Measured: an unoptimised
/// build overflows 2 MiB between 500 and 600 links of a binary chain.
pub const INLINE_HEIGHT: u32 = 128;

/// Stack reserved for each level of a tall tree, bytes. Measured per link
/// of a binary chain through every walk: about 4 KiB in an unoptimised
/// build, and between 16 and 32 KiB under AddressSanitizer (the fuzz
/// targets), so twice that. Reserved, not committed: a page is touched only
/// when the walk reaches it.
const BYTES_PER_LEVEL: usize = 64 << 10;

/// Stack kept besides, for what the walk calls at its leaves.
const BASE_BYTES: usize = 2 << 20;

/// Run `f`, a walk over a tree of `height`, with stack enough for it: where
/// it is called when the tree is short, else on a thread of its own whose
/// stack is sized by the height. A panic in `f` is the caller's panic.
///
/// Where no thread can be started (a target without threads, an exhausted
/// process), `f` runs where it is called.
pub fn deep<R: Send>(height: u32, f: impl FnOnce() -> R + Send) -> R {
    if height <= INLINE_HEIGHT {
        return f();
    }
    let bytes = BASE_BYTES.saturating_add((height as usize).saturating_mul(BYTES_PER_LEVEL));
    // Held where both sides can take it: a spawn that fails drops its
    // closure, and `f` must still run.
    let slot = Mutex::new(Some(f));
    let take = || slot.lock().unwrap_or_else(std::sync::PoisonError::into_inner).take();
    let ran = std::thread::scope(|s| {
        std::thread::Builder::new()
            .name("crab-r-deep".into())
            .stack_size(bytes)
            .spawn_scoped(s, || take().map(|f| f()))
            .ok()
            .map(|h| h.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic)))
    });
    match ran.flatten() {
        Some(r) => r,
        // The thread never started: `f` is still in the slot.
        None => match take() {
            Some(f) => f(),
            None => unreachable!("the closure runs once"),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn recurse(n: u32) -> u32 {
        // Each frame holds a buffer, so the depth costs real stack.
        let pad = std::hint::black_box([n as u8; 512]);
        if n == 0 {
            u32::from(pad[0])
        } else {
            recurse(n - 1) + 1
        }
    }

    #[test]
    fn short_trees_run_where_they_are_called() {
        let here = std::thread::current().id();
        assert_eq!(deep(0, || std::thread::current().id()), here);
        assert_eq!(deep(INLINE_HEIGHT, || std::thread::current().id()), here);
        assert_ne!(deep(INLINE_HEIGHT + 1, || std::thread::current().id()), here);
    }

    #[test]
    fn tall_trees_get_a_stack_for_their_height() {
        // 20,000 frames of over 512 bytes do not fit a 2 MiB test thread.
        let height = 20_000;
        assert_eq!(deep(height, || recurse(height)), height);
    }

    #[test]
    fn borrows_and_results_cross_over() {
        let mut seen = Vec::new();
        let text = String::from("borrowed");
        let n = deep(INLINE_HEIGHT + 1, || {
            seen.push(text.len());
            text.len()
        });
        assert_eq!((n, seen), (8, vec![8]));
    }

    #[test]
    fn a_panic_is_the_callers() {
        let r = std::panic::catch_unwind(|| deep(INLINE_HEIGHT + 1, || panic!("from the walk")));
        let msg = r.unwrap_err();
        assert_eq!(msg.downcast_ref::<&str>(), Some(&"from the walk"));
    }
}

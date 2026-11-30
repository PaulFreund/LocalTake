// Standalone fixture. The driver includes exact, hashed product source fragments
// for Color/Transfer, the CF owner, and the receive attachment reader above this
// file. It does not compile or run the application or a VideoToolbox decoder.
extern crate self as objc2_core_foundation;
use std::{ffi::c_void, ptr, ptr::NonNull};
#[repr(C)]
pub struct CFString { _opaque: [u8; 0] }
type Handle = *mut c_void;
#[cfg(not(target_os = "macos"))]
#[path = "model.rs"]
mod boundary;
#[cfg(target_os = "macos")]
#[path = "corevideo.rs"]
mod boundary;
use boundary::*;

#[derive(Clone, Copy, Debug)]
enum Spec { Missing, Text(&'static str), Number, Boolean }
#[derive(Clone, Copy, Debug, Default)]
struct Counts { queries: usize, copies: usize, releases: usize, outstanding: usize }
const P: [Spec; 7] = [Spec::Missing, Spec::Text("709"), Spec::Text("2020"), Spec::Text("601"), Spec::Text("srgb"), Spec::Number, Spec::Boolean];
const T: [Spec; 9] = [Spec::Missing, Spec::Text("709"), Spec::Text("srgb"), Spec::Text("pq"), Spec::Text("hlg"), Spec::Text("gamma"), Spec::Text("unknown"), Spec::Number, Spec::Boolean];
const M: [Spec; 7] = [Spec::Missing, Spec::Text("709"), Spec::Text("601"), Spec::Text("2020"), Spec::Text("srgb"), Spec::Number, Spec::Boolean];

// An explicit allow-list in test vocabulary, independent of the product CF
// comparisons, types and constants. Matrix 601 does not imply 601 primaries.
fn expected(p: usize, t: usize, m: usize) -> Color {
    match (p, t, m) {
        (1, 1, 1) => Color::Bt709Limited(Transfer::Bt709),
        (1, 2, 1) => Color::Bt709Limited(Transfer::Srgb),
        (1, 1, 2) => Color::Bt601Limited(Transfer::Bt709),
        (1, 2, 2) => Color::Bt601Limited(Transfer::Srgb),
        _ => Color::Unknown,
    }
}
fn apply(buffer: Handle, indices: (usize, usize, usize)) {
    for (key, spec) in [P[indices.0], T[indices.1], M[indices.2]].into_iter().enumerate() {
        set(buffer, key, spec);
    }
}
fn evaluate(buffer: Handle, indices: (usize, usize, usize)) -> Color {
    let before = counts();
    let got = color(buffer);
    assert_eq!(got, expected(indices.0, indices.1, indices.2), "tuple {indices:?}");
    let after = counts();
    assert_eq!(after.queries - before.queries, 3, "one query for every key");
    let present = usize::from(indices.0 != 0) + usize::from(indices.1 != 0) + usize::from(indices.2 != 0);
    assert_eq!(after.copies - before.copies, present, "each returned +1 is owned");
    assert_eq!(after.releases - before.releases, present, "every +1 released on every exit");
    assert_eq!(after.outstanding, 0, "no borrowed result or leaked CF copy");
    got
}
fn main() {
    let first = create();
    let second = create();
    let mut known = 0;
    let mut diagnostic = 0;
    for p in 0..P.len() {
        for t in 0..T.len() {
            for m in 0..M.len() {
                apply(first, (p, t, m));
                let got = evaluate(first, (p, t, m));
                if got == Color::Unknown { diagnostic += 1; } else { known += 1; }
                // The second buffer always remains explicitly sRGB/709. Its
                // attachments cannot supply a missing value in the first.
                apply(second, (1, 2, 1));
                assert_eq!(evaluate(second, (1, 2, 1)), Color::Bt709Limited(Transfer::Srgb));
            }
        }
    }
    assert_eq!((known, diagnostic), (4, 437));
    let transitions = [(1,1,1), (0,1,1), (1,2,1), (1,0,1), (1,1,2), (1,3,1), (1,2,2), (5,2,1), (1,1,1)];
    let mut saved = Vec::new();
    for tuple in transitions {
        apply(first, tuple);
        saved.push(evaluate(first, tuple));
    }
    assert_eq!(saved[0], Color::Bt709Limited(Transfer::Bt709));
    assert_eq!(saved[1], Color::Unknown);
    assert_eq!(saved[2], Color::Bt709Limited(Transfer::Srgb));
    assert_eq!(saved[3], Color::Unknown);
    assert_eq!(saved[4], Color::Bt601Limited(Transfer::Bt709));
    assert_eq!(saved[5], Color::Unknown);
    assert_eq!(saved[6], Color::Bt601Limited(Transfer::Srgb));
    assert_eq!(saved[7], Color::Unknown);
    assert_eq!(saved[8], saved[0]);
    assert_ne!(saved[0], Color::Bt709Full(Transfer::Bt709), "420v contract is limited range");
    assert_ne!(saved[4], Color::Bt601Full(Transfer::Bt709), "601 matrix keeps video range");
    destroy(first);
    destroy(second);
    let c = counts();
    assert_eq!(c.queries, (441 * 2 + transitions.len()) * 3);
    assert_eq!(c.copies, c.releases);
    assert_eq!(c.outstanding, 0);
    finished();
    println!("{{\"backend\":\"{}\",\"cartesianCases\":441,\"known\":4,\"diagnostic\":437,\"otherBufferChecks\":441,\"transitions\":9,\"queries\":{},\"copies\":{},\"releases\":{},\"outstanding\":0,\"productionColorAndOwnerFragments\":true,\"videoToolboxDecoded\":false,\"normalApplicationCompiled\":false}}", BACKEND, c.queries, c.copies, c.releases);
}

//! Reads (or with arguments sets) the AMD driver's frame limit.
//! amd | amd <0|1> <fps>
use framecap::driver::{Frtc, amd::Adlx};
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let n = |i: usize| args.get(i).and_then(|v| v.parse::<i32>().ok()).unwrap_or(0);
    let Some(adlx) = Adlx::open() else { println!("no AMD driver"); return };
    for card in adlx.cards() {
        if args.len() == 2 {
            println!("{:?}", card.set(Frtc { on: n(0) != 0, fps: n(1) }));
        }
        println!("{} #{}: {:?} range {:?}", card.name, card.id, card.read(), card.range());
    }
}

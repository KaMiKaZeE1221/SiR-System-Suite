//! Drives the driver cap by hand: driver <exe> <fps> <seconds> [stay]
//! Applies a cap as if <exe> (a full path) ran, waits, then puts everything back
//! ("stay" leaves without cleaning up, as a crash would).
use framecap::driver::{self, Target, amd::Adlx};

fn show(when: &str) {
    if let Some(adlx) = Adlx::open() {
        for card in adlx.cards() {
            println!("{when}: {:?}", card.read());
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        println!("restore: {:?}", driver::restore_all());
        return show("after restore");
    }
    show("before");
    let fps = args[1].parse().unwrap();
    let exe = args[0].rsplit('\\').next().unwrap().to_lowercase();
    let target = Target { pid: 1, exe, path: args[0].clone(), fps, started: None, system: Some("test") };
    println!("{:?}", driver::sync(&[target], true, &|_| Some(fps)));
    show("capped");
    std::thread::sleep(std::time::Duration::from_secs(args[2].parse().unwrap()));
    if args.get(3).is_none() {
        driver::sync(&[], false, &|_| None);
        show("after");
    }
}

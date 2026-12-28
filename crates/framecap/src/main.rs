//! `sir-framecap-inject32.exe <pid> <dll>`: loads the 32-bit limiter into a
//! 32-bit game for the (64-bit) suite. Exit code 0 on success.

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (Some(pid), Some(dll)) = (args.get(1).and_then(|pid| pid.parse::<u32>().ok()), args.get(2)) else {
        eprintln!("usage: sir-framecap-inject32 <pid> <dll>");
        std::process::exit(2);
    };
    match framecap::inject(pid, dll) {
        Ok(()) => {}
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(1);
        }
    }
}

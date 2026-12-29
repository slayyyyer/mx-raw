//! Sculpts and sews both riders anew and keeps them in `src/man.bin` and `src/woman.bin`, which the game carries.
//! Run it from the project's folder after any change to `src/figure.rs`, `src/sculpt.rs`, `src/cloth.rs` or `src/rig.rs`; a test says when it is due.
use mx_raw::{figure::{make, pack}, rig::Who};

fn main() {
    let made = [Who::Man, Who::Woman].map(|who| std::thread::spawn(move || (who, pack(&make(who)))));
    for t in made {
        let (who, data) = t.join().expect("a figure");
        let to = format!("src/{who:?}.bin").to_lowercase();
        std::fs::write(&to, &data).expect("the project's folder");
        println!("{to}: {} KB", data.len() / 1000);
    }
}

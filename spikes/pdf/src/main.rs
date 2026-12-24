use std::io::Write;

fn main() {
    let case = std::env::args().nth(1).unwrap_or_default();
    if case == "list" {
        println!("{}", pdf_spike::cases().join("\n"));
        return;
    }
    match pdf_spike::run(&case) {
        Ok(bytes) => std::io::stdout().write_all(&bytes).expect("write stdout"),
        Err(e) => {
            eprintln!("error: {e}");
            std::process::exit(1);
        }
    }
}

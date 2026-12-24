fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    if a.first().is_some_and(|x| x == "--help") {
        println!("Exemple : rmoney 240000 -72000 -1250");
        return;
    }
    match rmoney::run(&a) {
        Ok(s) => println!("{s}"),
        Err(e) => {
            eprintln!("{e} | rmoney --help");
            std::process::exit(2)
        }
    }
}

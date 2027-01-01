fn main() {
    let path = std::env::args().nth(1).expect("file");
    let dialect = std::env::args().nth(2).unwrap_or("tcl8.6".into());
    let source = std::fs::read_to_string(path).expect("read");
    std::thread::Builder::new().stack_size(64 << 20).spawn(move || {
        let t = std::time::Instant::now();
        let a = tcl_compiler::analyser::Analyser::new().analyse(&source, &dialect);
        println!("{} {:?}", a.diagnostics.len(), t.elapsed());
    }).unwrap().join().unwrap();
}

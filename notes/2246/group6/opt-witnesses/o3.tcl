proc p {} {
    set d {a 1}
    try {
        dict with d {set a 5; set d {q 1}; error boom}
    } on error {m} {
        puts "handler d=$d"
    }
    puts "end d=$d"
}
p

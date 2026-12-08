proc p {} {
    set d {a 1}
    dict with d {
        puts "inside d=$d a=$a"
        set d {k v}
        puts "inside2 d=$d"
    }
    puts "after d=$d"
}
p

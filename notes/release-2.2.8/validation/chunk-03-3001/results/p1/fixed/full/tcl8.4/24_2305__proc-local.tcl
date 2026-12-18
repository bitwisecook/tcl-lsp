puts "FXMARK 24_2305__proc-local"
proc p {} {
    set z a
    set ::z c
    puts a
}
p

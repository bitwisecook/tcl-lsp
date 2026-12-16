proc p {} {
    puts "[rename set saved_set][proc set args {return ok}][eval {set x 1}] $x"
}
p

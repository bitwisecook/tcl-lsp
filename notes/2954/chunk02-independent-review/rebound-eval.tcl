proc p {} {
    puts "[rename eval saved_eval][proc eval args {return ok}][eval {set x 1}] $x"
}
p

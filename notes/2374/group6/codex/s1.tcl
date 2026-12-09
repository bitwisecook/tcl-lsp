proc p {} {
    puts "[eval {set x 1}] $x"
}
p

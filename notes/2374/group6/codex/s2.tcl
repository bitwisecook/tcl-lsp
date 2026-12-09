proc p {} {
    puts "[uplevel 0 {set x 1}] $x"
}
p

proc p {} {
    eval [list set x 3]
    puts $x
    eval [list puts $x]
    eval [list puts "a b"]
}
p

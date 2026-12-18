proc p {} {
    set ::x clean
    global x
    set x [gets stdin]
    puts $::x
}
p

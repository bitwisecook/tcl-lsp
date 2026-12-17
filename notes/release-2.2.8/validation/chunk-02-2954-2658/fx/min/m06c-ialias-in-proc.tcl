proc p {} {
    interp alias {} mys {} set
    puts [list [mys x 1] $x]
}
p

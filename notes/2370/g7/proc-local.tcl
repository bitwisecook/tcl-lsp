proc p {} {
    set z a
    set ::z c
    set w $z
    puts $w
}
p

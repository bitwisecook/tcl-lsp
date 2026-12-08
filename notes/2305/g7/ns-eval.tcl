namespace eval foo {
    set z a
    set ::foo::z c
    set w $z
    puts $w
}

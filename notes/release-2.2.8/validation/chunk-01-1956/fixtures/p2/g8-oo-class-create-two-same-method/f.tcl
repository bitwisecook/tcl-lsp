# tcl-dialect: tcl8.6
oo::class create A {
    method m {} {return [my m2]}
    method m2 {} {return a}
}
oo::class create B {
    method m {} {return [my m2]}
    method m2 {} {return b}
}

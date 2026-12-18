# tcl-dialect: tcl8.6
oo::class create Foo {
    method define {} {return 1}
    method m {} {return [my define]}
}

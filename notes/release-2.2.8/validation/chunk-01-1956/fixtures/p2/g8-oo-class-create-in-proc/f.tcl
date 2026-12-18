# tcl-dialect: tcl8.6
proc mk {} {
    oo::class create Foo {
        method m {} {return 1}
    }
}
mk

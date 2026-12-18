# tcl-dialect: tcl8.6
oo::class create Foo {
    self method sm {} {return 1}
    method m {} {return 1}
}
Foo sm

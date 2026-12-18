# tcl-dialect: tcl8.6
oo::class create ::Foo {
    method m {} {return 1}
}
[::Foo new] m

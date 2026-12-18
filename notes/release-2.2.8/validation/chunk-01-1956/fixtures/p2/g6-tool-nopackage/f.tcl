# tcl-dialect: tcl8.6
tool::define Foo {
    method m {} {return 1}
}
[Foo new] m

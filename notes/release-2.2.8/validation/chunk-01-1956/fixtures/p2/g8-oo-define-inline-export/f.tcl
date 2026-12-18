# tcl-dialect: tcl8.6
oo::class create Foo {
    method m {} {}
}
oo::define Foo export m

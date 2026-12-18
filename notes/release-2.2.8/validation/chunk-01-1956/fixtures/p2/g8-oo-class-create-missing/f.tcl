# tcl-dialect: tcl8.6
oo::class create Foo {
    method m {} {return [my missing]}
}
[Foo new] nosuch

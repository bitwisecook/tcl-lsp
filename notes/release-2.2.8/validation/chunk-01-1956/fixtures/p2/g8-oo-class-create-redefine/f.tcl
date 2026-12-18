# tcl-dialect: tcl8.6
oo::class create Foo {
    method m {} {return 1}
}
oo::define Foo method m2 {} {return [my m]}

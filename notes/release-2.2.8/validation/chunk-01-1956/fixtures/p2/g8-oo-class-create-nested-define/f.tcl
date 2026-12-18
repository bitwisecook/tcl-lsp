# tcl-dialect: tcl8.6
oo::class create Foo {
    method m {} {oo::define [self class] method added {} {return 1}}
}

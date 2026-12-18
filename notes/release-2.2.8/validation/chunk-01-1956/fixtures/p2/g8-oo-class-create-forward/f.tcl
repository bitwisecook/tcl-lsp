# tcl-dialect: tcl8.6
oo::class create Foo {
    forward f string length
    method m {} {return [my f abc]}
}

# tcl-dialect: tcl8.6
oo::class create Meta {
    superclass oo::class
    method mm {} {return 1}
}
Meta create Foo {
    method m {} {return 1}
}

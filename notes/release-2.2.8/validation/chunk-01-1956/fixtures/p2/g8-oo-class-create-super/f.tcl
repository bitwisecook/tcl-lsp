# tcl-dialect: tcl8.6
oo::class create Base {
    method bm {} {return 1}
}
oo::class create Foo {
    superclass Base
    method m {} {return [my bm]}
}
[Foo new] m

# tcl-dialect: tcl8.6
oo::class create Foo {
    method m {} {return [my n]}
    method n {} {return 1}
}
[Foo new] m
Foo create o
o m

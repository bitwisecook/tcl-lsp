# tcl-dialect: tcl8.6
oo::class create Foo {}
Foo create o
oo::objdefine o {
    method m {} {return [my x]}
}

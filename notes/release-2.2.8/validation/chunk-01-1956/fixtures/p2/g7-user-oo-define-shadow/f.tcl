# tcl-dialect: tcl8.6
proc oo::define {args} {return x}
oo::class create Foo {}
oo::define Foo {
    method m {} {return 1}
}

# tcl-dialect: tcl8.6
oo::class create Foo {}
oo::define Foo constructor {a} {set x $a}

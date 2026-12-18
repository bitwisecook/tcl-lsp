# tcl-dialect: tcl8.6
oo::class create Foo {}
oo::define Foo destructor {set x $undefinedvar}

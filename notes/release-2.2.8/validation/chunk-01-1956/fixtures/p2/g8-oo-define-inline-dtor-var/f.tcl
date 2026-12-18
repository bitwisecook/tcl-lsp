# tcl-dialect: tcl8.6
oo::class create Foo {}
oo::define Foo constructor {} {set ::g 1}
oo::define Foo destructor {puts $::g}

# tcl-dialect: tcl8.6
oo::class create Foo {}
oo::define Foo self {
    method sm {} {return 1}
}
Foo sm

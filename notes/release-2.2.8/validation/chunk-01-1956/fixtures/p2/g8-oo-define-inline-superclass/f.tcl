# tcl-dialect: tcl8.6
oo::class create Base {
    method bm {} {}
}
oo::class create Foo {}
oo::define Foo superclass Base
[Foo new] bm

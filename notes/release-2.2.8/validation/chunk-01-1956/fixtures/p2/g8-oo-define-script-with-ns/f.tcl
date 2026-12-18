# tcl-dialect: tcl8.6
namespace eval ns {
    oo::class create Foo {}
    oo::define Foo {
        method m {} {return 1}
    }
}

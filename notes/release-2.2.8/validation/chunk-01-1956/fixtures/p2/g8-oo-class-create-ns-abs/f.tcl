# tcl-dialect: tcl8.6
namespace eval ns {
    oo::class create ::other::Foo {
        method m {} {return 1}
    }
}

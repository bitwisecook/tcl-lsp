# tcl-dialect: tcl8.6
namespace eval ns {
    package require clay
    clay::define Foo {
        method m {} {return 1}
    }
}

# tcl-dialect: tcl8.6
package require clay
namespace eval ::clay {
    proc define {n b} {return x}
}
clay::define Foo {
    method m {} {return 1}
}

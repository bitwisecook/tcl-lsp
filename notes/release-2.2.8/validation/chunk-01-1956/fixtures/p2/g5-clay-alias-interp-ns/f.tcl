# tcl-dialect: tcl8.6
package require clay
namespace eval ns {
    interp alias {} mydef {} ::clay::define
    mydef Foo {
        method m {} {return 1}
    }
}

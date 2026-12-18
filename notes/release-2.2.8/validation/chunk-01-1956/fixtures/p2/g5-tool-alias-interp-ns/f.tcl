# tcl-dialect: tcl8.6
package require tool
namespace eval ns {
    interp alias {} mydef {} ::tool::define
    mydef Foo {
        method m {} {return 1}
    }
}

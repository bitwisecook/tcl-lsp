# tcl-dialect: tcl8.6
package require clay
proc define {n b} {return x}
namespace eval ns {
    define Foo {
        method m {} {return 1}
    }
}

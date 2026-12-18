# tcl-dialect: tcl8.6
package require tool
proc define {n b} {return x}
namespace eval ns {
    define Foo {
        method m {} {return 1}
    }
}

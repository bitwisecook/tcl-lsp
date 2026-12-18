# tcl-dialect: tcl8.6
package require tool
namespace eval ::tool {
    define Foo {
        method m {} {return 1}
    }
}

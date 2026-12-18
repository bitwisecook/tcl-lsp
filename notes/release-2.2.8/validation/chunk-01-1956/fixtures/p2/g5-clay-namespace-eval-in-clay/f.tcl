# tcl-dialect: tcl8.6
package require clay
namespace eval ::clay {
    define Foo {
        method m {} {return 1}
    }
}

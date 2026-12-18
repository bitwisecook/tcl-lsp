# tcl-dialect: tcl8.6
package require clay
namespace eval ns {
    variable counter 0
    clay::define Foo {
        method m {} {variable counter; incr counter}
    }
}

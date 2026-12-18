# tcl-dialect: tcl8.6
package require clay
namespace eval ns {
    clay::define [namespace current]::Foo {
        method m {} {return 1}
    }
}

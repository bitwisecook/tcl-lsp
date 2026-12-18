# tcl-dialect: tcl8.6
package require clay
namespace eval ::clay {namespace export define}
namespace import ::clay::define
define Foo {
    method m {} {return 1}
}
[Foo new] m

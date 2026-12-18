# tcl-dialect: tcl8.6
package require tool
namespace eval ::tool {namespace export define}
namespace eval ns {
    namespace import ::tool::define
    define Foo {
        method m {} {return 1}
    }
    [Foo new] m
}

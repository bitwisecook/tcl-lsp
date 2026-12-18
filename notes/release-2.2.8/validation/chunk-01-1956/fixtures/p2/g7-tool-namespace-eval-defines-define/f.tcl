# tcl-dialect: tcl8.6
package require tool
namespace eval ::tool {
    proc define {n b} {return x}
}
tool::define Foo {
    method m {} {return 1}
}

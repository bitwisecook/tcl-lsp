# tcl-dialect: tcl8.6
package require tool
namespace eval ::tool {namespace export define}
namespace import ::tool::define
proc define {n b} {return $n}
define Foo {
    method m {} {return 1}
}

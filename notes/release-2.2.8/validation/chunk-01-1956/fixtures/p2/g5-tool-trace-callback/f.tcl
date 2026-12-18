# tcl-dialect: tcl8.6
package require tool
tool::define Foo {
    method run {} {trace add variable ::x write [namespace code [list my cb]]}
    method cb {args} {return 1}
}

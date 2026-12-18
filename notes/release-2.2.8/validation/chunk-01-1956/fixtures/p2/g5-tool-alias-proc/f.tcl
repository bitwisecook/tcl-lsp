# tcl-dialect: tcl8.6
package require tool
proc mydef {args} {::tool::define {*}$args}
mydef Foo {
    method m {} {return 1}
}
[Foo new] m

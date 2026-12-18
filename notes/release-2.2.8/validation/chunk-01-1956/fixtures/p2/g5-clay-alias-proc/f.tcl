# tcl-dialect: tcl8.6
package require clay
proc mydef {args} {::clay::define {*}$args}
mydef Foo {
    method m {} {return 1}
}
[Foo new] m

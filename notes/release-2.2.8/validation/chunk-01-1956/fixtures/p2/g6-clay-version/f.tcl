# tcl-dialect: tcl8.6
package require clay 0.8
clay::define Foo {
    method m {} {return 1}
}
[Foo new] m

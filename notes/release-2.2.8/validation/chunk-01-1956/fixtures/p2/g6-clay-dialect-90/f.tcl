# tcl-dialect: tcl8.6
# tcl-dialect: tcl9.0
package require clay
clay::define Foo {
    method m {} {return 1}
}
[Foo new] m

# tcl-dialect: tcl8.6
package require clay
interp alias {} mydef {} ::clay::define
mydef Foo {
    method m {} {return 1}
}
[Foo new] m

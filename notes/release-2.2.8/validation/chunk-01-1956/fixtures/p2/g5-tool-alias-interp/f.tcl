# tcl-dialect: tcl8.6
package require tool
interp alias {} mydef {} ::tool::define
mydef Foo {
    method m {} {return 1}
}
[Foo new] m

# tcl-dialect: tcl8.6
package require clay
[Foo new]
clay::define Foo {
    method m {} {return 1}
}

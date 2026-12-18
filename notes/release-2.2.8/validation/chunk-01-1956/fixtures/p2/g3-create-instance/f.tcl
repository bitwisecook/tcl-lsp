# tcl-dialect: tcl8.6
package require clay
clay::define Foo {
    method m {} {return 1}
}
Foo create obj
obj m
obj destroy

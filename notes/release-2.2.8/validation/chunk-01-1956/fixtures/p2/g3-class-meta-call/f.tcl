# tcl-dialect: tcl8.6
package require clay
clay::define Foo {
    method m {} {return 1}
}
Foo clay get x
Foo meta

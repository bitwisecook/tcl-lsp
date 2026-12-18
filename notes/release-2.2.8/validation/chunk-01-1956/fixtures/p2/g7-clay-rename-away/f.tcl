# tcl-dialect: tcl8.6
package require clay
rename ::clay::define ::mydef
mydef Foo {
    method m {} {return 1}
}
clay::define Bar {
    method m {} {return 1}
}

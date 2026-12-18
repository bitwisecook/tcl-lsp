# tcl-dialect: tcl8.6
package require clay
clay::define Foo {
    method define {} {return 1}
}
clay::define Bar {
    method m {} {return [[Foo new] define]}
}

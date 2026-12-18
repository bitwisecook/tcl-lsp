# tcl-dialect: tcl8.6
package require clay
clay::define Foo {
    method m {} {return 1}
}
clay::define Foo {
    method m2 {} {return [my m]}
}
[Foo new] m2

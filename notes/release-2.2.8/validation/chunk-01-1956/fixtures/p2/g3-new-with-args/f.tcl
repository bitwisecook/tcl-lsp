# tcl-dialect: tcl8.6
package require clay
clay::define Foo {
    constructor {a b} {set x $a}
    method m {} {return 1}
}
Foo new 1 2

# tcl-dialect: tcl8.6
package require clay
clay::define A {
    method m {} {return a}
}
clay::define B {
    method m {} {return b}
}
[A new] m
[B new] m

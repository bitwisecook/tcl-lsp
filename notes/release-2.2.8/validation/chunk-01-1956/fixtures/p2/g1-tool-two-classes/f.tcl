# tcl-dialect: tcl8.6
package require tool
tool::define A {
    method m {} {return a}
}
tool::define B {
    method m {} {return b}
}
[A new] m
[B new] m

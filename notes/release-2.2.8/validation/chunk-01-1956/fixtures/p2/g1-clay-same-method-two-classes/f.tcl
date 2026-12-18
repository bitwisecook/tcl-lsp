# tcl-dialect: tcl8.6
package require clay
clay::define A {
    method m {} {return [my m2]}
    method m2 {} {return a}
}
clay::define B {
    method m {} {return [my m2]}
    method m2 {} {return b}
}

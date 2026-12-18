# tcl-dialect: tcl8.6
package require clay
clay::define A {
    method m {} {return 1}
}
proc ::clay::define args {return x}
clay::define B {
    method m {} {return 1}
}

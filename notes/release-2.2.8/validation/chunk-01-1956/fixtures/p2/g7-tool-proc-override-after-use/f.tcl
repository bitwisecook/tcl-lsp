# tcl-dialect: tcl8.6
package require tool
tool::define A {
    method m {} {return 1}
}
proc ::tool::define args {return x}
tool::define B {
    method m {} {return 1}
}

# tcl-dialect: tcl8.6
package require tool
tool::define A {
    method m {} {return [my m2]}
    method m2 {} {return a}
}
tool::define B {
    method m {} {return [my m2]}
    method m2 {} {return b}
}

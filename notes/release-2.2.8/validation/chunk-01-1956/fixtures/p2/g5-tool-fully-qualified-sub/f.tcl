# tcl-dialect: tcl8.6
package require tool
tool::define ::a::b::C {
    method m {} {return 1}
}
[::a::b::C new] m

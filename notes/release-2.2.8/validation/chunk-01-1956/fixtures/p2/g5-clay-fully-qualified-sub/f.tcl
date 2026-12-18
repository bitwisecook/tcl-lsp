# tcl-dialect: tcl8.6
package require clay
clay::define ::a::b::C {
    method m {} {return 1}
}
[::a::b::C new] m

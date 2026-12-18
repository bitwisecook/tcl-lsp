# tcl-dialect: tcl8.6
package require clay
package require tool
clay::define C {
    method m {} {return 1}
}
tool::define T {
    method m {} {return 1}
}
[C new] m
[T new] m

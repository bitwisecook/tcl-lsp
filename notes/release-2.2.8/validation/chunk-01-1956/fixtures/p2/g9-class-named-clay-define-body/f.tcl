# tcl-dialect: tcl8.6
package require clay
clay::define define {
    method m {} {return 1}
}
[define new] m

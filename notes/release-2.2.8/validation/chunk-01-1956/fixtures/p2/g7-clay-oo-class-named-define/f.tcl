# tcl-dialect: tcl8.6
package require clay
oo::class create define {
    method m {} {return 1}
}
clay::define Real {
    method m {} {return 1}
}
[define new] m

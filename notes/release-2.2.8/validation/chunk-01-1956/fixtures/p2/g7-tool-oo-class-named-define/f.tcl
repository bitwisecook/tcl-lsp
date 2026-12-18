# tcl-dialect: tcl8.6
package require tool
oo::class create define {
    method m {} {return 1}
}
tool::define Real {
    method m {} {return 1}
}
[define new] m

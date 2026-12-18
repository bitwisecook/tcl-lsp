# tcl-dialect: tcl8.6
package require clay
proc mk {n} {
    clay::define $n {
        method m {} {return 1}
    }
}

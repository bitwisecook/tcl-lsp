# tcl-dialect: tcl8.6
package require clay
foreach c {A B} {
    clay::define $c {
        method m {} {return 1}
    }
}

# tcl-dialect: tcl8.6
package require tool
foreach c {A B} {
    tool::define $c {
        method m {} {return 1}
    }
}

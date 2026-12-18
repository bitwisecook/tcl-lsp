# tcl-dialect: tcl8.6
package require clay
clay::define Existing {
    method m {} {return 1}
}
rename ::clay::define {}
clay::define Ghost {
    method m {} {return 1}
}

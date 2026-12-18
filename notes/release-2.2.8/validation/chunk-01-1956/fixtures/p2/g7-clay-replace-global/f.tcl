# tcl-dialect: tcl8.6
package require clay
clay::define Existing {
    method m {} {return 1}
}
proc ::clay::define args {return replacement}
::clay::define Ghost {
    method m {} {return 1}
}

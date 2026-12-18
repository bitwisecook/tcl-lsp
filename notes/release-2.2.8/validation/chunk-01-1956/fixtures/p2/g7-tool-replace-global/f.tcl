# tcl-dialect: tcl8.6
package require tool
tool::define Existing {
    method m {} {return 1}
}
proc ::tool::define args {return replacement}
::tool::define Ghost {
    method m {} {return 1}
}

# tcl-dialect: tcl8.6
package require clay
proc mine {args} {return mine}
interp alias {} ::clay::define {} mine
::clay::define Ghost {
    method m {} {return 1}
}

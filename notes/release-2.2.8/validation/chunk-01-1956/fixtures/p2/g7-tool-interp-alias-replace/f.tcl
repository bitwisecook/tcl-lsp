# tcl-dialect: tcl8.6
package require tool
proc mine {args} {return mine}
interp alias {} ::tool::define {} mine
::tool::define Ghost {
    method m {} {return 1}
}

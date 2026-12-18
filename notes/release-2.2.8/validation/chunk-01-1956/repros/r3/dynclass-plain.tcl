# tcl-dialect: tcl8.6
proc mk {n} {
    oo::class create $n {
        method m {} {return 1}
    }
}

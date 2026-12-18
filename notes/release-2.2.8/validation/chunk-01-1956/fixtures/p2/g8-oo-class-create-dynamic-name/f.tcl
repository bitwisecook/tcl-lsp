# tcl-dialect: tcl8.6
foreach n {A B} {
    oo::class create $n {
        method m {} {return 1}
    }
}

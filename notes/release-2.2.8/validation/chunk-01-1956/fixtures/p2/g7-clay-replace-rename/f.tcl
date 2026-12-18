# tcl-dialect: tcl8.6
package require clay
clay::define Existing {
    method m {} {return 1}
}
rename ::clay::define ::clay::define_orig
proc ::clay::define {n b} {return [::clay::define_orig $n $b]}
clay::define Wrapped {
    method m {} {return 1}
}

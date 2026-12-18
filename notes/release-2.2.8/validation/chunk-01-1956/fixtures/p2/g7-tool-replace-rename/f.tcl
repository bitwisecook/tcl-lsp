# tcl-dialect: tcl8.6
package require tool
tool::define Existing {
    method m {} {return 1}
}
rename ::tool::define ::tool::define_orig
proc ::tool::define {n b} {return [::tool::define_orig $n $b]}
tool::define Wrapped {
    method m {} {return 1}
}

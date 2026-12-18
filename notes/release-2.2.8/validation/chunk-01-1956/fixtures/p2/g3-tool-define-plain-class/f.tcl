# tcl-dialect: tcl8.6
package require tool
oo::class create Plain {
    method pm {} {return 1}
}
tool::define Plain {
    method added {} {return 1}
}

# tcl-dialect: tcl8.6
package require clay
oo::class create Plain {
    method pm {} {return 1}
}
clay::define Plain {
    method added {} {return 1}
}
[Plain new] added

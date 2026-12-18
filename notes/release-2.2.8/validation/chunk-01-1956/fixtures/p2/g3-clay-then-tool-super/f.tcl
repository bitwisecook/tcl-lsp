# tcl-dialect: tcl8.6
package require clay
package require tool
clay::define C {
    method cm1 {} {return 1}
}
tool::define T {
    superclass C
    method m {} {return [my cm1]}
}

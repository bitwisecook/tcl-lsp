# tcl-dialect: tcl8.6
package require clay
clay::define A {
    method am {} {return [my bm]}
}
clay::define Base {
    method bm {} {return 1}
}
clay::define B {
    superclass Base
}

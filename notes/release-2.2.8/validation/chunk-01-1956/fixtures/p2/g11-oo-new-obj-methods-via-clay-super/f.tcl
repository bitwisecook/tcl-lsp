# tcl-dialect: tcl8.6
package require clay
clay::define Base {
    method bm {x} {return $x}
}
oo::class create Sub {
    superclass Base
}
[Sub new] bm

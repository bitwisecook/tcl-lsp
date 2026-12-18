# tcl-dialect: tcl8.6
package require clay
oo::class create P {
    method pm {} {return 1}
}
clay::define C {
    method cm {} {return 1}
}
[P new] pm
[C new] cm

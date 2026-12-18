# tcl-dialect: tcl8.6
package require clay
clay::define Foo {
    constructor {} {puts $nosuchvar}
}
set o [Foo new]
$o m

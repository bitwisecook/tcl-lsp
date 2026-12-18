# tcl-dialect: tcl8.6
package require tool
tool::define Foo {
    constructor {} {puts $nosuchvar}
}
set o [Foo new]
$o m

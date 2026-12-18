# tcl-dialect: tcl8.6
package require clay
clay::define Foo {
    destructor {puts $nosuchvar}
}
set o [Foo new]
$o m

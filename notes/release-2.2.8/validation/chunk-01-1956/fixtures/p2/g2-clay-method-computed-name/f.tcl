# tcl-dialect: tcl8.6
package require clay
clay::define Foo {
    set n m
    method $n {} {return 1}
}
set o [Foo new]
$o m

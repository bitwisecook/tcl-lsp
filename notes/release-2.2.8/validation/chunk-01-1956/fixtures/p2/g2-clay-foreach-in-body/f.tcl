# tcl-dialect: tcl8.6
package require clay
clay::define Foo {
    foreach n {a b} {
        method $n {} {return 1}
    }
}
set o [Foo new]
$o m

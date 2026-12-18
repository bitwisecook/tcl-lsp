# tcl-dialect: tcl8.6
package require clay
clay::define Foo {
    method m {} {return 1}
    mixin ::oo::object
}
set o [Foo new]
$o m

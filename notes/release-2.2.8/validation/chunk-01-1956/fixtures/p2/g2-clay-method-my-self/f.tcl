# tcl-dialect: tcl8.6
package require clay
clay::define Foo {
    method m {} {return [my m2]}
    method m2 {} {return [self]}
}
set o [Foo new]
$o m

# tcl-dialect: tcl8.6
package require clay
clay::define Foo {
    method m {} {return 1}
    set x 1
    puts $x
}
set o [Foo new]
$o m

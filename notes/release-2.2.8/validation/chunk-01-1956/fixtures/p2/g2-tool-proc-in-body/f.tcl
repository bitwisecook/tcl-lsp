# tcl-dialect: tcl8.6
package require tool
tool::define Foo {
    method m {} {return 1}
    set x 1
    puts $x
}
set o [Foo new]
$o m

# tcl-dialect: tcl8.6
package require tool
tool::define Foo {
    method m {} {return [my missing]}
}
set o [Foo new]
$o m

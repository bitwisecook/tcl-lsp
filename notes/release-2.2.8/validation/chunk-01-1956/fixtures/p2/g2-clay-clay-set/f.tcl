# tcl-dialect: tcl8.6
package require clay
clay::define Foo {
    clay set property color red
    method m {} {return [my clay get property color]}
}
set o [Foo new]
$o m

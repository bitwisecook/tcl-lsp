# tcl-dialect: tcl8.6
package require tool
tool::define Foo {
    constructor {} {set ::g 1}
    method m {} {return $::g}
}
set o [Foo new]
$o m

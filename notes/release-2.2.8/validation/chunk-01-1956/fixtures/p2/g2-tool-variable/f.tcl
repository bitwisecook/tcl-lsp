# tcl-dialect: tcl8.6
package require tool
tool::define Foo {
    variable v
    method m {} {return $v}
}
set o [Foo new]
$o m

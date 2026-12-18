# tcl-dialect: tcl8.6
package require clay
clay::define Foo {
    private method pm {} {return 1}
    method m {} {return [my pm]}
}
set o [Foo new]
$o m

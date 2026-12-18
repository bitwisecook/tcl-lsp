# tcl-dialect: tcl8.6
package require clay
clay::define Foo {
    method m {} {return 1}
}
set o [Foo new]
$o clay
$o destroy
$o nosuch

# tcl-dialect: tcl8.6
package require clay
clay::define Foo {
    class_method cm {} {return cm}
    method m {} {return 1}
}
set o [Foo new]
$o m

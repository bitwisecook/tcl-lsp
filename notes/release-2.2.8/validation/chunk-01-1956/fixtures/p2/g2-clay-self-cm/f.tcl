# tcl-dialect: tcl8.6
package require clay
clay::define Foo {
    class_method cm {} {return 1}
    method m {} {return [[self class] cm]}
}
set o [Foo new]
$o m

# tcl-dialect: tcl8.6
package require clay
clay::define Foo {
    class_method cm {} {return cm}
}
Foo cm
Foo missingcm

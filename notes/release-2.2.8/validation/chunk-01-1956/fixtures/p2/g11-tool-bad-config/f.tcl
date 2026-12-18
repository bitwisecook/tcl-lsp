# tcl-dialect: tcl8.6
package require tool
tool::define Foo {
    option color {default red}
}
Foo create x
x configure -nosuch 1

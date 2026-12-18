# tcl-dialect: tcl8.6
package require tool
tool::define Foo {
    option color {default red}
    method m {} {return [my cget color]}
}
Foo create x
x configure color blue
x cget color

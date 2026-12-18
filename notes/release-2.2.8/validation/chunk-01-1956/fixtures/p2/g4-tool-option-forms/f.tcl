# tcl-dialect: tcl8.6
package require tool
tool::define Foo {
    option color {default red}
    option size {default 3}
    property pp 1
    variable vv 2
    method m {} {return $vv}
    constructor {} {my configurelist {}}
}

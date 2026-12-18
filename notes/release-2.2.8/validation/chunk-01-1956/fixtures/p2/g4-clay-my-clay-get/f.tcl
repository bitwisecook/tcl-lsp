# tcl-dialect: tcl8.6
package require clay
clay::define Foo {
    clay set property color red
    method m {} {return [my clay get property color]}
    method n {} {my clay set property color blue}
}

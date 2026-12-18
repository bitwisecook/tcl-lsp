# tcl-dialect: tcl8.6
package require clay
clay::define Foo {
    method m {} {return [[self class] new]}
    method n {} {return [[self class] create x]}
}

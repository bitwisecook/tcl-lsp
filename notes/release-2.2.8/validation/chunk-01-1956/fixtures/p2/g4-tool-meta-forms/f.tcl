# tcl-dialect: tcl8.6
package require tool
tool::define Foo {
    meta set info x y
    method m {} {return [my meta]}
}

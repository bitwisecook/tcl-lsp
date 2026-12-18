# tcl-dialect: tcl8.6
package require clay
set pkg clay
${pkg}::define Foo {
    method m {} {return 1}
}

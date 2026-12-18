# tcl-dialect: tcl8.6
package require tool
set pkg tool
${pkg}::define Foo {
    method m {} {return 1}
}

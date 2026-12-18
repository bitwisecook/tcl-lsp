# tcl-dialect: tcl8.6
package require tool
tool::define Foo {
    method f {} {next}
    filter f
}

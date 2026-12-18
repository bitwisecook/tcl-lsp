# tcl-dialect: tcl8.6
package require tool
tool::define Foo {
    coroutine co {} {yield 1}
}

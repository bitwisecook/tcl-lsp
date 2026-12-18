# tcl-dialect: tcl8.6
package require tool
namespace eval foo {
    proc define {name body} {return $name}
    define Ghost {
        method m {} {return 1}
    }
}
tool::define Real {
    method m {} {return 1}
}

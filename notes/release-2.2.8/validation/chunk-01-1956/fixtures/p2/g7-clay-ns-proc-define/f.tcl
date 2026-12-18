# tcl-dialect: tcl8.6
package require clay
namespace eval foo {
    proc define {name body} {return $name}
    define Ghost {
        method m {} {return 1}
    }
}
clay::define Real {
    method m {} {return 1}
}

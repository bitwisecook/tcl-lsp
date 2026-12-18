# tcl-dialect: tcl8.6
package require clay
clay::define Base {
    constructor {a} {set x $a}
}
clay::define Sub {
    superclass Base
    constructor {a} {next $a}
}
[Sub new 1]

# tcl-dialect: tcl9.1
package require Tk 9.1
namespace eval app {}
oo::class create ::app::tk {self method attribtable args {return swallowed}}
rename ::app::tk ::app::saved
namespace eval app {
    tk attribtable attrs
    attrs pathnames
}

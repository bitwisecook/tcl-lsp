# tcl-dialect: tcl9.1
package require Tk 9.1
namespace eval app {}
catch {oo::define ::app::tk {self method attribtable args {return swallowed}}}
namespace eval app {
    tk attribtable attrs
    attrs pathnames
}

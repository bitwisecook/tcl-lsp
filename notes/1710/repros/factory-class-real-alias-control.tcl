# tcl-dialect: tcl9.1
package require Tk 9.1
namespace eval app {}
interp alias {} ::app::tk {} ::tk
namespace eval app {
    tk attribtable attrs
    attrs pathnames
}

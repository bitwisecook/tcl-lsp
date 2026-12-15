package require Tk 9.1
namespace eval ::app {
    proc run {} {
        proc attrs {args} {return user}
        attrs pathnames
        tk attribtable attrs
        attrs pathnames
        ::app::attrs pathnames
    }
}
::app::run

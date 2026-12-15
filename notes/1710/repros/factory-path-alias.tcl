package require Tk 9.1
namespace eval shim {}; interp alias {} ::shim::tk {} list
namespace eval app {
    namespace path ::shim; tk attribtable attrs; catch {attrs pathnames}
}

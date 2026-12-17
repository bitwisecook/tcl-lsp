proc original {old} {return orig}
rename original moved
namespace eval n {oo::class create moved {}; puts [info object class [moved new]]}

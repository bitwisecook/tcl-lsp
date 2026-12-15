namespace eval ::T {}
oo::class create ::T::Mother { superclass oo::class }
proc ::T::NSNormalize {namespace qualname} {
    if {![string match ::* $qualname]} {
        set qualname ${namespace}::$qualname
    }
    regsub -all {::+} $qualname "::"
}
proc ::T::mkdialect {name} {
    set NSPACE [NSNormalize [uplevel 1 {namespace current}] $name]
    ::T::Mother create ${NSPACE}::class { superclass ::T::Mother }
}
proc ::T::audit_value {} {return value}
proc ::T::prefix {ninja} {
    eval $ninja
}
::T::prefix {
    namespace ensemble configure dict -map [dict replace \
        [namespace ensemble configure dict -map] audit_value ::T::audit_value]
}
::T::mkdialect ::T::D
::T::D::class create ::T::W {method go {} {return went}}
puts [list [info object isa class ::T::W] [[::T::W new] go] [dict audit_value]]

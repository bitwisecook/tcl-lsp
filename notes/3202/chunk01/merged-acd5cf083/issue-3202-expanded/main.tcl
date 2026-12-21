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
proc ::T::prefix {} {apply {{required} {return done}} {*}{}}
::T::prefix
::T::mkdialect ::T::D
proc ::T::helper {} {error stop}
::T::D::class create ::T::W {method go {} {return went}}
puts [[::T::W new] go]

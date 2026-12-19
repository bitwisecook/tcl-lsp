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
proc ::T::foo {a} {}
proc ::T::prefix {ninja} {eval $ninja}
::T::prefix {::T::foo 1 2}
::T::mkdialect ::T::D
::T::D::class create ::T::W {method go {} {return went}}
puts [[::T::W new] go]

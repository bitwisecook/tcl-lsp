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
proc ::T::known {} {}
proc ::T::prefix {name} {
    if {[info commands $name] ne {}} {return -code error stop}
    set after 1
}
::T::prefix ::T::known
::T::mkdialect ::T::D
::T::D::class create ::T::W {method go {} {return went}}
puts [list [info object isa class ::T::W] [[::T::W new] go]]

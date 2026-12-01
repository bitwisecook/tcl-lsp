# TclOO, compared with tclsh 8.4.20 to 9.1.0 (8.4 and 8.5 have no TclOO, so
# their answers are the errors those releases give). Each case is named
# after the former tcl-vm unit test whose behaviour it observes.

## original_abstract_bootstrap_surface
list [info commands ::oo::abstract] [info commands ::oo::class] [info commands ::oo::configurable]

## original_abstract_class_refuses_instances
oo::abstract create A
oo::class create B {superclass A}
list [catch {A new} m] $m [catch {A create a} m] $m [info object class [B create b]] [info object class A]

## original_abstract_metaclass_methods
list [lsort [info class methods oo::abstract -all]] [lsort [info class methods oo::class -all]]

## original_abstract_command_replacement_keeps_the_class
rename ::oo::abstract ::MovedAbstract
MovedAbstract create M
list [info commands ::oo::abstract] [info object class M] [info object isa class M]

## original_bootstrap_objects_publish_their_namespaces
set r {}
foreach name {::oo::object ::oo::class} {
    set ns [info object namespace $name]
    lappend r [namespace exists $ns] [expr {$ns ne ""}]
}
lappend r [namespace exists ::missing_original_oo_private_namespace]

## object_eval_returns_its_script_result
oo::object create O
list [catch {namespace eval [info object namespace O] {my eval {return VALUE}}} r] $r

## object_eval_concatenates_its_arguments
oo::object create O
list [catch {namespace eval [info object namespace O] {my eval return VALUE}} r] $r

## variable_info_reports_declared_variables
oo::class create C {variable PUBLIC}
C create O
oo::objdefine O variable OPUBLIC
list [info class variables C] [info object variables O] [catch {info class variables ::missing} m] $m [catch {info object variables ::missing} m] $m [catch {info class variables C EXTRA} m] $m

## variable_info_private_option
oo::class create C {variable PUBLIC; private variable PRIVATE}
C create O
oo::objdefine O {variable OPUBLIC; private variable OPRIVATE}
list [info class variables C] [info class variables C -private] [info object variables O] [info object variables O -private]

## variable_info_validates_the_option_before_the_target
set r {}
foreach option {-priv -private -bad} {
    lappend r [catch {info class variables ::does_not_exist $option} m] $m
    lappend r [catch {info object variables ::does_not_exist $option} m] $m
}
lappend r [catch {info class variables ::does_not_exist -private EXTRA} m] $m

## tcloo_info_ensembles
list [info commands ::oo::InfoClass] [info commands ::oo::InfoObject] [catch {info class superclasses oo::class} m] $m

## specialized_object_info_after_rename
oo::object create O
set before [info object class O]
rename O renamed
list $before [info object isa object renamed] [info object isa object O] [catch {info object class O} m] $m

## variable_mapping_survives_method_changes
oo::class create MappingC {
    variable outer
    constructor {} {set outer OUTER}
    method get {} {return $outer}
}
MappingC create m
oo::define MappingC method ordinary {} {return OK}
oo::define MappingC variable outer inner
list [m get] [m ordinary] [info class variables MappingC]

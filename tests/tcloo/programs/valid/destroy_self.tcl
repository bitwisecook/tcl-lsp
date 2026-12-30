oo::class create C {method bye {} {my destroy}}
set o [C new]; $o bye; puts [info object isa object $o]

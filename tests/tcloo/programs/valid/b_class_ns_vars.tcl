oo::class create C {
    constructor {} {namespace upvar [info object namespace [self class]] cnt cnt; if {![info exists cnt]} {set cnt 0}; incr cnt}
    method n {} {namespace upvar [info object namespace [self class]] cnt cnt; return $cnt}
}
C new; puts [[C new] n]

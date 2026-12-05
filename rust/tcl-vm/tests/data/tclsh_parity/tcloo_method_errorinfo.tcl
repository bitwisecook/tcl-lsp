proc show {script} {
    catch {uplevel 1 $script}
    puts "$::errorCode | $::errorInfo"
    puts ----
}
if {[info commands ::oo::class] eq ""} {
    puts "no TclOO"
} else {
    oo::class create C {
        constructor {} { if {[info exists ::cfail]} { error cbad } }
        destructor { if {[info exists ::dfail]} { error dbad } }
        method x {} {
            error xbad
        }
        method y {} { my x }
        method helper {} { plain }
        method fw args {}
        forward fw plain
    }
    proc plain {} { error plainbad }
    C create o
    show {o x}
    show {o y}
    show {o helper}
    show {o fw}
    oo::objdefine o method z {} { error zbad }
    show {o z}
    set ::cfail 1
    show {C new}
    unset ::cfail
    set ::dfail 1
    C create d
    show {d destroy}
    proc bgerror {m} { puts "bgerror $m: $::errorCode | $::errorInfo" }
    C create d2
    show {rename d2 {}}
    puts "before update"
    update
    unset ::dfail
    oo::class create M { method x {} { error mx } }
    oo::define C mixin M
    show {o x}
    oo::class create U { method unknown {m args} { error "no $m" } }
    show {[U new] missing}
    oo::class create F {
        method f args { if {[self target] eq {::F g}} { error filterbad }; next {*}$args }
        filter f
        method g {} {}
        method h {} { error hbad }
    }
    F create fo
    show {fo g}
    show {fo h}
    oo::class create Abcdefghijabcdefghijabcdefghijabcdefghijabcdefghijabcdefghijklm {
        method mabcdefghijabcdefghijabcdefghijabcdefghijabcdefghijabcdefghijklm {} { error long }
    }
    show {[Abcdefghijabcdefghijabcdefghijabcdefghijabcdefghijabcdefghijklm new] mabcdefghijabcdefghijabcdefghijabcdefghijabcdefghijabcdefghijklm}
}

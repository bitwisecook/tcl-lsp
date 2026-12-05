proc try {script} {
    set code [catch {uplevel 1 $script} res]
    puts "$code <$res>"
}
if {[info commands ::oo::class] eq ""} {
    puts "no TclOO"
} else {
    oo::class create C {
        method unknown {m args} { return "unknown:$m:$args" }
    }
    C create c
    try {c -sync get k}
    try {c nosuch}

    oo::class create D {
        method unknown {m} { return U:$m }
        method p {} { return p }
        unexport p
        method callp {} { my p }
        method miss {} { my a b }
    }
    D create d
    try {d p}
    try {d callp}
    try {d unknown z}
    try {d a b}
    try {d miss}

    oo::class create Base {
        method unknown {m args} { return "base:$m:$args" }
    }
    oo::class create Derived { superclass Base }
    oo::class create Override {
        superclass Base
        method unknown {m args} { return "override([next $m {*}$args])" }
    }
    Derived create der
    Override create ovr
    try {der x 1}
    try {ovr x 1}

    oo::class create Mix {
        method unknown {m args} { return "mix([next $m {*}$args])" }
    }
    oo::class create WithMix { superclass Base; mixin Mix }
    WithMix create wm
    try {wm y 2}
    Derived create om
    oo::objdefine om mixin Mix
    try {om y 3}
    Derived create own
    oo::objdefine own method unknown {m args} { return "own:$m" }
    try {own z}

    oo::class create E { method foo {} { return foo } }
    E create e
    try {e bar}
    try {e unknown bar}
    oo::objdefine e method t {} { my unknown bar }
    try {e t}
    oo::objdefine e method t {} { my unknown }
    try {e t}

    oo::class create G { method destroy {} { puts "G destroy"; next } }
    G create g
    g destroy
    puts "g gone: [expr {[info commands g] eq ""}]"

    oo::class create F {
        method trace args {
            puts "filter [self method] target=[self target] filter=[self filter] args=$args"
            next {*}$args
        }
        filter trace
        method unknown {m args} { return "F unknown $m" }
        method real {x} { return "real $x" }
        method inner {} { my real 1 }
    }
    F create f
    try {f real 7}
    try {f missing a b}
    try {f inner}
    puts "class filters: [info class filters F]"
    F create f2
    oo::objdefine f2 {
        method otrace args { puts "otrace [self filter]"; next {*}$args }
        filter otrace
    }
    puts "object filters: [info object filters f2]"
    try {f2 nope}
    f2 destroy
    try {f2 real 1}
    oo::define F filter -clear
    try {f real 2}
    try {f missing}
    try {f eval {self target}}

    oo::class create FM {
        method mf args { puts "mixin filter [self filter]"; next {*}$args }
        filter mf
    }
    oo::class create FB {
        method bf args { puts "base filter [self filter]"; next {*}$args }
        filter bf
        method unknown args { return "FB unknown $args" }
    }
    oo::class create FD { superclass FB; mixin FM }
    FD create fd
    try {fd whatever 1}
    oo::define FB filter bf bf
    puts "dup filters: [info class filters FB]"
    try {fd whatever 2}

    oo::class create Plain { method m {} { return m } }
    Plain create plain
    try {plain other}

    oo::class create K {
        variable n
        method f args { incr n; my helper; next {*}$args }
        filter f
        method helper {} { my leaf }
        method leaf {} { return leaf }
        method go {} { return go }
        method count {} { return $n }
    }
    K create k
    try {k go}
    oo::define K filter -clear
    try {k count}

    oo::class create EF {
        method f args { lappend ::eflog [self target]; next {*}$args }
        filter f
        method mk {} { my eval {set y 7}; my eval {set y} }
        method local {} { my eval {set z 1}; set z }
        method bad {} { my eval {error bad} }
        method none {} { my eval }
    }
    EF create ef
    try {ef mk}
    try {ef local}
    try {ef bad}
    try {ef none}
    oo::objdefine ef export eval
    try {ef eval {set y}}
    puts "eval filtered: $::eflog"

    oo::class create MetaF {
        superclass oo::class
        method f args { lappend ::mlog [self target]; next {*}$args }
        filter f
    }
    MetaF create MC { method hi {} { return hi } }
    MC new
    MC create named
    puts "factory filtered: $::mlog"
    try {named hi}
}

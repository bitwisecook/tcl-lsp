# What `array` calls itself in an argument-count error, and which command
# `array set` names when its target cannot be an array.
proc row {label script} {
    set status [catch {uplevel #0 $script} result]
    set code {}
    if {$status} {set code $::errorCode}
    puts [list $label $status $result $code]
}

set set set; set size size; set default default
foreach {label script} {
    bare            {array}
    unknown-alone   {array bogus}
    unknown         {array bogus a}
    ambiguous       {array s a}
    empty-member    {array {} a}
    set             {array set a}
    set-alone       {array set}
    set-dynamic     {array $set a}
    set-prefix      {array se a}
    exists-alone    {array exists}
    exists          {array exists a b}
    size            {array size a b}
    size-dynamic    {array $size a b}
    names-alone     {array names}
    names           {array names a b c d}
    get             {array get a b c}
    unset           {array unset a b c}
    statistics      {array statistics}
    startsearch     {array startsearch a b}
    anymore         {array anymore a}
    donesearch      {array donesearch a}
    nextelement     {array nextelement a}
    for             {array for a b}
    default         {array default get}
    default-set     {array default set a}
    default-dynamic {array $default set a}
    default-get     {array default get a b}
    default-exists  {array default exists a b}
    default-unset   {array default unset a b}
    global          {::array}
    global-set      {::array set a}
    global-exists   {::array exists a b}
    member-set      {::tcl::array::set a}
    member-exists   {::tcl::array::exists}
    member-names    {::tcl::array::names a b c d}
    member-get      {::tcl::array::get a b c}
    member-anymore  {::tcl::array::anymore a}
    member-for      {::tcl::array::for a b}
    member-default  {::tcl::array::default set a}
} {row $label $script}

rename array vector
row renamed-set {vector set a}
row renamed-size {vector size a b}
rename vector array

# The same in a procedure body and where the value is used.
foreach {label body} {
    set     {array set a}
    exists  {array exists a b}
    default {array default set a}
    value-set  {set x [array set a]}
    value-size {set x [array size a b]}
} {
    proc usage {} $body
    row proc-$label usage
}

# From 8.6 a procedure compiles `array set`, which makes the array first.
set pairs {k v}
foreach {target setup} {
    element {upvar 0 e(x) a}
    scalar  {set a 1}
    linked  {upvar #0 ::linked a}
} {
    foreach {label command} {
        literal  {array set a {k v}}
        pairs    {array set a {k v l w}}
        empty    {array set a {}}
        list     {array set a $::pairs}
        nolist   {set none {}; array set a $none}
        odd      {array set a {k}}
        odd-list {set odd k; array set a $odd}
        prefix   {array se a {k v}}
        global   {::array set a {k v}}
        member   {::tcl::array::set a {k v}}
        dynamic  {array $::set a {k v}}
        name     {set n a; array set $n {k v}}
        value    {set x [array set a {k v}]}
        eval     {eval {array set a {k v}}}
    } {
        set ::linked 1
        proc store {} "$setup; $command"
        row $target-$label store
    }
}
upvar 0 g(x) alias
row top-element {array set alias {k v}}
row top-element-empty {array set alias {}}
row top-scalar {array set set {k v}}
row top-scalar-empty {array set set {}}
row element-name {array set b(k) {k v}}
proc promoted {} {
    upvar 0 e(x) a
    catch {array set a {}}
    list [array exists a] [array names e]
}
row element-not-promoted promoted

# A list the compiled command rejects leaves the array it made.
foreach {label list} {odd k open "\{"} {
    proc rejected {list} {list [catch {array set made $list}] [array exists made]}
    row rejected-$label [list rejected $list]
}

# A missing namespace is reported before the list is read.
foreach {label list} {full {k v} empty {} odd k open "\{"} {
    row namespace-$label [list array set nosuch::a $list]
    proc missing {} [list array set nosuch::a $list]
    row namespace-proc-$label missing
}

# Only the array part of an element name has a namespace.
foreach {label name} {
    index a(no::x) index-root a(::x) rooted ::a(no::x)
    both nosuch::a(k) both-index nosuch::a(::k) open no::x(
} {
    foreach {kind list} {full {k v} empty {} odd k} {
        row element-$label-$kind [list array set $name $list]
        proc element {} [list array set $name $list]
        row element-proc-$label-$kind element
    }
}

# 8.4 and 8.5 run the array trace before they count arguments.
proc traced {name element op} {
    puts [list trace $name $element $op [uplevel 1 [list array exists $name]]]
}
foreach {label command} {
    set       {array set q {k v l w}}
    set-count {array set q}
    size      {array size q b}
    anymore   {array anymore q}
} {
    proc watched {} "trace add variable q array traced; $command"
    row traced-$label watched
}

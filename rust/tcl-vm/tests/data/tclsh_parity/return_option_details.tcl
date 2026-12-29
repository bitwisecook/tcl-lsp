# The order of the return options, the options an error keeps, and the line of a
# loop code that leaves a procedure (`iPtr->errorLine` is then the last one set).
proc keys {options} {dict keys $options}
proc breaks {} {
    set x 1
    break
}
proc continues {} {
    set x 1

    continue
}
proc evaluates {} {
    set x 1
    eval break
}
proc nested {} {

    breaks
}
proc after_error {} {
    catch {

        error a}
    set y 3
    break
}
proc returns_code {} {
    set x 1

    return -level 0 -code break
}
foreach script {
    breaks continues evaluates nested after_error returns_code
    {eval {
        set y 1
        breaks}}
} {
    puts [list [catch $script message] $message $errorInfo]
}
catch breaks
puts $errorInfo
catch {

    error a}
catch breaks
puts $errorInfo
catch {

    error a}
catch {breaks}
puts $errorInfo
proc in_procedure {script} {
    catch {

        error a}
    catch $script
    set ::errorInfo
}
foreach script {breaks {set a 1; breaks} {eval breaks} {uplevel #0 breaks} {namespace eval :: breaks}} {
    puts [list $script [in_procedure $script]]
}
if {[info tclversion] >= 8.5} {
    foreach script {
        {error a}
        {error a b}
        {error a {}}
        {error a b {c d}}
        {error a {} {c d}}
        {error a b {}}
        {set}
        breaks
        {return}
        {return -code error a}
        {return -code error -errorcode {c d} a}
        {return -code error -errorinfo b -errorcode {c d} a}
        {return -errorcode {c d} -k v -code error -level 0 a}
        {return -level 0 -code error -errorline 7 -errorinfo b a}
        {return -level 0 -code error -errorline 7 a}
        {return -level 0 -code 5 -errorcode {c d} -k v a}
        {return -options {-k v -code error -level 0 -j w} a}
        {lindex {a b} x}
        {array get nosuch x y}
    } {
        set code [catch $script message options]
        puts [list $script $code $message [keys $options]]
        puts [list [catch {return -options $options $message} again kept] $again [keys $kept]]
    }
    proc own {code} {return -options [list -code $code -level 0 -k v -errorcode {c d} -errorinfo i] z}
    foreach code {0 1 2 3 4 5} {
        catch {own $code} message options
        puts [list $code $message [keys $options] [dict exists $options -k]]
        catch {eval own $code} message options
        puts [list $code $message [keys $options]]
    }
    apply {{} {
        catch {own 3} message options
        puts [list $message [keys $options] [dict get $options -errorinfo]]
        catch {error a b {c d}} message options
        puts [list $message [keys $options]]
        catch {

            nosuch
        } message options
        puts [dict get $options -errorline]
    }}
}
if {[info tclversion] >= 8.6} {
    catch {throw {c d} a} message options
    puts [list $message [keys $options]]
    catch {try {error a b {c d}} on error {m o} {error x y z}} message options
    puts [list $message [keys $options] [keys [dict get $options -during]]]
    catch {try {error a} finally {error x y z}} message options
    puts [list $message [keys $options] [keys [dict get $options -during]]]
}

# Lines count from the body's first line, wherever the procedure is defined.
proc caught_lines {} {
    set lines {}
    catch {nosuch} message options
    lappend lines [dict get $options -errorline]
    catch {

        error x} message options
    lappend lines [dict get $options -errorline]
    catch {
        error x y} message options
    lappend lines [dict get $options -errorline]
    foreach i 1 {catch {
        nosuch} message options}
    lappend lines [dict get $options -errorline]
    catch {foreach i 1 {

        error x}} message options
    lappend lines [dict get $options -errorline]
    catch {set value [
        nosuch]} message options
    lappend lines [dict get $options -errorline]
    catch {eval {

        nosuch}} message options
    lappend lines [dict get $options -errorline]
}
proc substitution {} {
    set x 1
    set y [string length [
        error a]]
}
proc expression {} {
    set x 1
    expr {1 + [

        nosuch]}
}
proc bodies {} {
    foreach a {1 2} {
        while 1 {
            switch $a {
                1 {
                    error a}}}}
}
if {[info tclversion] >= 8.5} {
    puts [caught_lines]
}
foreach script {substitution expression bodies} {
    catch $script
    puts $errorInfo
}

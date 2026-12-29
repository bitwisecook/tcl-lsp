# errorInfo after an execution trace fails, and of errors while a step trace exists
proc say {tag} {global errorInfo errorCode; puts "$tag|$errorInfo|$errorCode"}
proc bad args {error boom}
proc g args {return 1}
foreach op {enter leave enterstep leavestep} {
    trace add execution g $op bad
    catch g; say "$op catch g"
    catch {puts [g]}; say "$op word"
    catch {expr {[g]+1}}; say "$op expr"
    catch {if 1 {
        g
    }}; say "$op if"
    set s {
        set z 1
        g}
    # 8.5 alone leaves the `catch` of a computed script out after a step trace.
    set computed [expr {![string match *step $op]}]
    if {$computed} {catch $s; say "$op var"}
    catch {namespace eval :: g}; say "$op nseval"
    if {$computed} {catch [list g]; say "$op list"}
    proc h {} {
        set x 1
        g
        set y 1
    }
    catch h; say "$op h"
    proc h {} {
        set x [g]
    }
    catch h; say "$op h2"
    proc h {} {catch {
        g 
    }}
    h; say "$op h3"
    proc h {} {return -code error [g]}
    catch h; say "$op h4"
    trace remove execution g $op bad
}
proc h {} {
    trace add execution g enter bad
    g
}
catch h; say late
trace remove execution g enter bad
proc f args {set q 1; error own}
foreach op {enter leave enterstep leavestep} {
    trace add execution f $op bad
    catch {f 1}; say "$op f"
    proc h {} {
        set x 1
        f 2 
        set y 1
    }
    catch h; say "$op h"
    trace remove execution f $op bad
}
proc ret args {return -code 7 hey}
proc brk args {return -code break hey}
foreach op {enter leave enterstep leavestep} {foreach t {ret brk} {
    trace add execution g $op $t
    puts [catch {g 1} m]:$m:$errorInfo
    trace remove execution g $op $t
}}
proc bad2 args {error boom info code}
trace add execution g enter bad2
catch {g 1}; say info
proc h {} {
   set x 1
   if 1 {
      g [string repeat ab 40] $x \
          2
   }
}
catch h; say long
trace remove execution g enter bad2
trace add execution set enter bad
catch {set  zz  1}; say set
proc h {} {
   list
   set zz 1
}
catch h; say hset
trace remove execution set enter bad
trace add execution g enter bad
proc h {} {
   list
   foreach x {1 2} {
      list
      g $x }
}
catch h; say foreach
interp alias {} ga {} g al
catch {ga 1}; say alias
catch {namespace eval nn {namespace export *; proc g args {}; namespace ensemble create}
trace add execution nn::g enter bad}
catch {nn g 1}; say ens
catch {lsort -command g {a b}}; say lsort
catch {eval g 1}; say eval
catch {eval {g 1 }}; say eval2
trace remove execution g enter bad
proc g args {error boom}
proc q {} {return 1}
trace add execution q enterstep list
catch {if 1 {
    g
}}; say if
catch {expr {[g]+1}}; say expr
catch {puts [g]}; say puts
catch {puts [list a [g]]}; say puts2
catch {foreach x 1 {g}}; say foreach
catch {eval {if 1 {g}}}; say eval
catch {catch {g} m; g}; say catch
proc h {} {if 1 {
  g}}
catch h; say h
proc h {} {expr {[g]+1}}
catch h; say h2
proc h {} {foreach x 1 {g}}
catch h; say h3
proc h {} {eval {set x [g]}}
catch h; say h3
catch {while 1 {g}}; say while
catch {switch a {a {g}}}; say switch
catch {catch {if 1 {g}} m; error $m $::errorInfo}; say nested
proc g args {return 1}
trace add execution g enter bad
proc h {} {
    list
    set y [g $argv0 "a b"  ]
}
set x 5
catch {g $x   {a  b}}; say spacing
catch {puts [g $x   {a  b}  ]}; say spacing2

# `tmsh::`, `iapp::` and `script::` command inventory: iApp implementation

## Question

plan Q20 and bigip-name-checks BIGIP-NAME-061/066: which `tmsh::`, `iapp::` and `script::` commands exist in an iApp implementation, a `cli script` and iCall, and does `tmsh::run` exist?

Filed under [tmsh-iapp-script-inventory](../bigip/questions/tmsh-iapp-script-inventory.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the iApp implementation context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The probe body is identical in every context of this set; only the wrapper and the emitter differ. Each labelled script runs under `catch` with `eval`.

## Script

```tcl-visible
sys application template /Common/bnc_aq {
  actions { definition {
    implementation {
proc bq_emit {label value} { regsub -all {[\r\n]+} $value { / } value; set f [open /var/tmp/bnc_bq_aa3fc1d9.out a]; puts $f "BQ|iapp|$label|$value"; close $f }
set bq_obs {
    tmsh {lsort [info commands ::tmsh::*]}
    tmsh-procs {lsort [info procs ::tmsh::*]}
    iapp {lsort [info commands ::iapp::*]}
    iapp-procs {lsort [info procs ::iapp::*]}
    script {lsort [info commands ::script::*]}
    tmsh-run {info commands ::tmsh::run}
    namespaces {list [namespace children ::tmsh] [namespace children ::iapp] [namespace exists ::script]}
    vars-tmsh {lsort [info vars ::tmsh::*]}
    vars-iapp {lsort [info vars ::iapp::*]}
    vars-global {lsort [info globals]}
}
foreach {bq_l bq_s} $bq_obs {
    set bq_c [catch {eval $bq_s} bq_r]
    if {[string length $bq_r] <= 700} { bq_emit $bq_l "$bq_c|$bq_r"; continue }
    for {set bq_i 0} {$bq_i * 700 < [string length $bq_r]} {incr bq_i} {
        bq_emit "$bq_l#$bq_i" "$bq_c|[string range $bq_r [expr {$bq_i * 700}] [expr {$bq_i * 700 + 699}]]"
    }
}
bq_emit done 1
    }
    presentation {

    }
  } }
}
sys application service /Common/bnc_aq_svc {
 template /Common/bnc_aq
}
```

## Results

### BIG-IP 21.1.0.1 build 0.0.26, iApp implementation

- Recorded version: BIG-IP 21.1.0.1 build 0.0.26
- Recorded input channel: `execute-action definition`, lines the implementation appended to a file under `/var/tmp`
- Exit status: Not recorded
- Standard output: Not recorded
- Standard error: Not recorded
- Recorded result:

```text-visible
LOAD rc=0
RUN rc=0
LOG BQ|iapp|tmsh|0|::tmsh::cd ::tmsh::cp ::tmsh::create ::tmsh::delete ::tmsh::expand_macro ::tmsh::generate ::tmsh::get_config ::tmsh::get_field_names ::tmsh::get_field_value ::tmsh::get_ifile_text ::tmsh::get_name ::tmsh::get_status ::tmsh::get_type ::tmsh::include ::tmsh::install ::tmsh::list ::tmsh::load ::tmsh::log ::tmsh::log_dest ::tmsh::log_level ::tmsh::modify ::tmsh::publish ::tmsh::pwd ::tmsh::reset-stats ::tmsh::restart ::tmsh::run ::tmsh::run_proc ::tmsh::save ::tmsh::show ::tmsh::start ::tmsh::stateless ::tmsh::stop ::tmsh::version
LOG BQ|iapp|tmsh-procs|0|
LOG BQ|iapp|iapp|0|::iapp::apm_config ::iapp::conf ::iapp::debug ::iapp::destination ::iapp::downgrade_template ::iapp::get_ca_certs ::iapp::get_items ::iapp::get_provisioned ::iapp::get_user ::iapp::is ::iapp::make_safe_password ::iapp::pool_members ::iapp::process_flags ::iapp::pull ::iapp::safe_display ::iapp::substa ::iapp::template ::iapp::tmos_version ::iapp::upgrade_template
LOG BQ|iapp|iapp-procs|0|::iapp::apm_config ::iapp::conf ::iapp::debug ::iapp::destination ::iapp::downgrade_template ::iapp::get_ca_certs ::iapp::get_items ::iapp::get_provisioned ::iapp::get_user ::iapp::is ::iapp::make_safe_password ::iapp::pool_members ::iapp::process_flags ::iapp::pull ::iapp::safe_display ::iapp::substa ::iapp::template ::iapp::tmos_version ::iapp::upgrade_template
LOG BQ|iapp|script|0|
LOG BQ|iapp|tmsh-run|0|::tmsh::run
LOG BQ|iapp|namespaces|0|{} ::iapp::legacy 1
LOG BQ|iapp|vars-tmsh|0|::tmsh::app_name ::tmsh::app_name_path ::tmsh::app_template_action ::tmsh::app_template_name ::tmsh::argc ::tmsh::argv ::tmsh::csh
LOG BQ|iapp|vars-iapp|0|
LOG BQ|iapp|vars-global|0|auto_path bq_c bq_l bq_obs bq_r bq_s env errorCode errorInfo macro_definition pkginit tcl_libPath tcl_library tcl_patchLevel tcl_pkgPath tcl_platform tcl_version
LOG BQ|iapp|done|1
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.

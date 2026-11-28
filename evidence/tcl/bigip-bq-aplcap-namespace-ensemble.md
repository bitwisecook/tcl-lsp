# APL callback capability: `namespace.ensemble`

## Question

`experiments/name-handling/f5/REQUEST.md` F5-N01, APL context: which namespace subcommands, interp forms and dynamic definition operations exist when Tcl runs in an iApp APL presentation callback? The earlier capability run (`nh20261012aplcap1`) prepared this template but its browser step was never completed; this records that step. Case `namespace.ensemble`.

Filed under [f5-name-handling-request](../bigip/questions/f5-name-handling-request.md).

## Assumptions

Rendered on 2026-11-28 against BIG-IP 21.1.0.1 build 0.0.26 (VE on `tank`) in Chrome, logged in as admin, by selecting the template on the Application Services Create form without submitting it. The option values were read from the rendered form's DOM and their `NHO|…` hexadecimal rows decoded; duplicate rows were collapsed. The template was deleted afterwards.

## Script

Fixture: [bigip-iapp-apl-cap-b](fixtures/bigip-iapp-apl-cap-b.md)

- case: `namespace.ensemble`

### nh_setup

```tcl-visible
namespace eval ::__nh_nh20261012aplcap1_namespace_ensemble {}⟦EOF⟧
```

### nh_operation

```tcl-visible
namespace eval ::__nh_nh20261012aplcap1_namespace_ensemble {namespace ensemble create -command facade -map {}}⟦EOF⟧
```

### nh_cleanup

```tcl-visible
if {[namespace exists ::__nh_nh20261012aplcap1_namespace_ensemble]} {namespace delete ::__nh_nh20261012aplcap1_namespace_ensemble}; foreach nh_cmd [info commands ::__nh_nh20261012aplcap1_namespace_ensemble_*] {rename $nh_cmd {}}; list [namespace exists ::__nh_nh20261012aplcap1_namespace_ensemble] [info commands ::__nh_nh20261012aplcap1_namespace_ensemble_*]⟦EOF⟧
```


## Results

### BIG-IP 21.1.0.1 build 0.0.26, iApp APL callback

- Recorded version: BIG-IP 21.1.0.1 build 0.0.26; Tcl patchlevel 8.4.6.
- Recorded input channel: browser Application Services template choice callback.
- Exit status: Not recorded.
- Standard output: Not recorded.
- Standard error: Not recorded.
- Recorded result: decoded below.

These are the rendered option values, decoded; completion codes are the callback's caught Tcl codes.

- setup, completion 0, result: empty
- lookup, completion 1, result:

```text-visible
bad option "ensemble": must be children, code, current, delete, eval, exists, export, forget, import, inscope, origin, parent, qualifiers, tail, or which⟦EOF⟧
```

- lookup errorcode: `NONE`
- runtime-cleanup, completion 0, result: `0 {}`

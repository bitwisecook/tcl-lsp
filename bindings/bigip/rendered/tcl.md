# BIG-IP Tcl binding

[Manual index](../README.md) · [Source](../tcl/bigip.man)

## Synopsis

- package require **Tcl 8.6**
- package require **bigip::binding 1.0**

- **::bigip::invoke** *request* ?*executable*?

## Description

Add the directory containing pkgIndex.tcl to auto_path. The package uses an installed f5-query executable.

**::bigip::invoke** *request* ?*executable*?

Pass one JSON request string. The return value contains result or error. A failed process raises a Tcl error.

```tcl
lappend auto_path /path/to/bindings/bigip/tcl
package require bigip::binding
set request {{"version":1,"operation":"monitor_policy","input":"/Common/tcp"}}
puts [::bigip::invoke $request]
```

## JSON integration

Applications using Tcllib can build input with json::write and decode the response with json::json2dict. See the shared README for other operations.

## API reference

- [::bigip::invoke](#synopsis)
- [JSON integration](#json-integration)

[Operations and error codes](protocol/README.md)
